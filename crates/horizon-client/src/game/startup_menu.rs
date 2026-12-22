//! The interactive title before world resources exist. Uses only the menu
//! atlas/panorama; transfers the actual screen and queued entry to Game.
use super::*;
use horizon_client::{
    clipboard::{self, AppendSelection, SystemClipboard},
    options_ui::{Event, OptionsUi, Page},
    profiles::{InstanceProfile, ProfileStore},
};
use winit::{event::KeyEvent, keyboard::ModifiersState};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LauncherPage {
    #[default]
    Home,
    Builds,
    Mods,
    Account,
    Settings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ProfileNameMode {
    #[default]
    Rename,
    Create,
    Duplicate,
    OfflineName,
}

/// Horizon Blocks launcher styling, kept renderer-only so layout and interaction
/// logic stay independent from the visual theme.
fn launcher_theme_color(hex: u32) -> u32 {
    horizon_client::hud::rgba(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
        255,
    )
}

fn launcher_shade_color(hex: u32, shade: i16) -> u32 {
    let channel = |shift: u32| (((hex >> shift) & 0xff) as i16 + shade).clamp(0, 255) as u8;
    horizon_client::hud::rgba(channel(16), channel(8), channel(0), 255)
}

/// Keep the Blocks header below the notch while retaining its full content height.
fn launcher_topbar_height(height: f32, safe_top: f32) -> f32 {
    (safe_top + 56.0).min(height)
}

/// Pixel-stone page, with the shared Blocks palette and its compact top bar.
fn launcher_draw_background(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    width: f32,
    height: f32,
    safe_top: f32,
) {
    let theme = horizon_theme::BLOCKS_DARK;
    batch.fill(
        atlas,
        0.0,
        0.0,
        width,
        height,
        launcher_theme_color(theme.page),
    );

    let tile_size = horizon_theme::TILE_TEXELS as f32 * horizon_theme::TILE_TEXEL;
    let columns = (width / tile_size).ceil() as usize;
    let rows = (height / tile_size).ceil() as usize;
    for row in 0..rows {
        for column in 0..columns {
            let shade = horizon_theme::TILE_SHADES[(column.wrapping_mul(13) + row.wrapping_mul(7))
                % horizon_theme::TILE_SHADES.len()];
            if shade == 0 {
                continue;
            }
            let x = column as f32 * tile_size;
            let y = row as f32 * tile_size;
            batch.fill(
                atlas,
                x,
                y,
                tile_size.min(width - x),
                tile_size.min(height - y),
                launcher_shade_color(theme.page, shade),
            );
        }
    }

    let topbar_height = launcher_topbar_height(height, safe_top);
    batch.fill(
        atlas,
        0.0,
        0.0,
        width,
        topbar_height,
        launcher_theme_color(theme.side),
    );
    batch.fill(
        atlas,
        0.0,
        (topbar_height - 1.0).max(0.0),
        width,
        1.0,
        launcher_theme_color(theme.rule),
    );
}

/// Square inventory panel: dark outline, a 2 px upper bevel, a 4 px lower lip.
fn launcher_draw_card(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    accent: u32,
) {
    let theme = horizon_theme::BLOCKS_DARK;
    let outline = launcher_theme_color(theme.outline);
    batch.fill(atlas, x, y, width, height, outline);
    batch.fill(
        atlas,
        x + 2.0,
        y + 2.0,
        (width - 4.0).max(0.0),
        (height - 6.0).max(0.0),
        launcher_theme_color(theme.panel),
    );
    batch.fill(
        atlas,
        x + 2.0,
        y + 2.0,
        (width - 4.0).max(0.0),
        2.0_f32.min((height - 4.0).max(0.0)),
        launcher_theme_color(theme.bevel),
    );
    batch.fill(
        atlas,
        x + 2.0,
        y + 2.0,
        2.0_f32.min((width - 4.0).max(0.0)),
        (height - 6.0).max(0.0),
        launcher_theme_color(theme.bevel),
    );
    batch.fill(
        atlas,
        x + 2.0,
        y + height - 4.0,
        (width - 4.0).max(0.0),
        2.0_f32.min((height - 2.0).max(0.0)),
        launcher_theme_color(theme.lip),
    );
    batch.fill(
        atlas,
        x + 4.0,
        y + 5.0,
        3.0_f32.min((width - 8.0).max(0.0)),
        (height - 10.0).max(0.0),
        accent,
    );
}

/// Square block button with a beveled top and a darker 4 px foot.
fn launcher_draw_button(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    top: u32,
    bottom: u32,
) {
    let theme = horizon_theme::BLOCKS_DARK;
    batch.fill(
        atlas,
        x,
        y,
        width,
        height,
        launcher_theme_color(theme.outline),
    );
    batch.fill(
        atlas,
        x + 2.0,
        y + 2.0,
        (width - 4.0).max(0.0),
        (height - 6.0).max(0.0),
        top,
    );
    batch.fill(
        atlas,
        x + 2.0,
        y + 2.0,
        (width - 4.0).max(0.0),
        2.0_f32.min((height - 4.0).max(0.0)),
        launcher_theme_color(theme.button_bevel),
    );
    batch.fill(
        atlas,
        x + 2.0,
        y + height - 4.0,
        (width - 4.0).max(0.0),
        2.0_f32.min((height - 2.0).max(0.0)),
        bottom,
    );
}

/// Center the 18-unit launcher text line box vertically inside a block button.
fn launcher_button_label_y(button_y: f32, button_height: f32) -> f32 {
    button_y + ((button_height - 18.0) / 2.0).max(0.0)
}

/// Draw headings and controls in Pixelify; explanatory text remains Geist.
fn launcher_text(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    text: &str,
    x: f32,
    y: f32,
    color: u32,
    strong: bool,
) {
    use horizon_client::ui_theme::Face;
    let (face, size, line) = if strong {
        (Face::PixelSemibold, 13.0, 18.0)
    } else {
        (Face::Regular, 12.0, 18.0)
    };
    let mut ui = horizon_client::ui_theme::Ui::hud(atlas, batch, (0.0, 0.0));
    ui.text_line(face, size, line, x, y, color, text);
    ui.finish();
}

/// Draw verification codes and machine-readable values in Geist Mono.
fn launcher_mono_text(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    text: &str,
    x: f32,
    y: f32,
    color: u32,
) {
    let mut ui = horizon_client::ui_theme::Ui::hud(atlas, batch, (0.0, 0.0));
    ui.text_line(
        horizon_client::ui_theme::Face::Mono,
        12.0,
        18.0,
        x,
        y,
        color,
        text,
    );
    ui.finish();
}

/// The width used for headings, buttons and navigation labels.
fn launcher_text_width(atlas: &HudAtlas, text: &str) -> f32 {
    horizon_client::ui_theme::measure_hud(
        atlas,
        horizon_client::ui_theme::Face::PixelSemibold,
        13.0,
        text,
    )
}

/// Clipping must leave room for both the display face and regular Geist copy.
fn launcher_clip_width(atlas: &HudAtlas, text: &str) -> f32 {
    let display = horizon_client::ui_theme::measure_hud(
        atlas,
        horizon_client::ui_theme::Face::PixelSemibold,
        13.0,
        text,
    );
    let body = horizon_client::ui_theme::measure_hud(
        atlas,
        horizon_client::ui_theme::Face::Regular,
        12.0,
        text,
    );
    display.max(body)
}

fn launcher_navigation_text_width(atlas: &HudAtlas, text: &str) -> f32 {
    horizon_client::ui_theme::measure_hud(
        atlas,
        horizon_client::ui_theme::Face::PixelSemibold,
        11.0,
        text,
    )
}

fn launcher_navigation_text(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    text: &str,
    center_x: f32,
    y: f32,
    color: u32,
) {
    let width = launcher_navigation_text_width(atlas, text);
    let mut ui = horizon_client::ui_theme::Ui::hud(atlas, batch, (0.0, 0.0));
    ui.text_line(
        horizon_client::ui_theme::Face::PixelSemibold,
        11.0,
        16.0,
        center_x - width / 2.0,
        y,
        color,
        text,
    );
    ui.finish();
}

/// Progress and completion messages emitted by the background resource installer.
enum ResourceInstallMessage {
    Progress {
        stage: horizon_client::runtime_archive::InstallStage,
        completed: u64,
        total: u64,
    },
    Finished(std::result::Result<u64, String>),
}

/// Shared sidebar geometry for both drawing and hit-testing.
/// Compact landscape layouts reserve enough room for all five destinations.
/// Convert UIKit safe-area values from points to the launcher's HUD units.
fn launcher_safe_insets_to_hud(points: [f32; 4], native_scale: f32, gui_scale: f32) -> [f32; 4] {
    let factor = native_scale.max(1.0) / gui_scale.max(1.0);
    points.map(|inset| (inset * factor).max(0.0))
}

fn launcher_sidebar_layout(height: f32) -> (f32, f32, f32) {
    if height < 390.0 {
        (88.0, 28.0, 2.0)
    } else if height < 500.0 {
        (92.0, 38.0, 5.0)
    } else {
        (98.0, 46.0, 8.0)
    }
}

fn launcher_bottom_nav_index(x: f32, y: f32, width: f32, height: f32) -> Option<usize> {
    if width <= 0.0 || height < 58.0 || x < 0.0 || x > width || y < height - 58.0 || y > height {
        return None;
    }
    let item_width = width / 5.0;
    Some(((x / item_width).floor() as usize).min(4))
}

fn launcher_page_from_navigation_index(index: usize) -> LauncherPage {
    match index {
        0 => LauncherPage::Home,
        1 => LauncherPage::Builds,
        2 => LauncherPage::Mods,
        3 => LauncherPage::Account,
        _ => LauncherPage::Settings,
    }
}

fn launcher_profile_list_top(height: f32) -> f32 {
    if height < 300.0 {
        98.0
    } else if height < 350.0 {
        104.0
    } else {
        112.0
    }
}

fn launcher_profile_card_height(height: f32) -> f32 {
    if height < 350.0 { 48.0 } else { 64.0 }
}

/// Keep launcher actions clear of the persistent bottom navigation bar.
fn launcher_home_button_layout(height: f32) -> (f32, f32, f32) {
    if height < 390.0 {
        // Landscape iPhones have very little vertical space. Keep the selected
        // profile and Play action separated; build management remains reachable
        // from the navigation drawer instead of overlapping the Play button.
        // The profile card is compressed to 52 units; keep the Play control
        // eight units above the persistent 58-unit bottom navigation.
        (height - 104.0, 38.0, height + 1.0)
    } else if height < 500.0 {
        let navigation_top = height - 58.0;
        let builds_height = launcher_home_builds_height(height);
        let builds_y = navigation_top - 12.0 - builds_height;
        let play_height = 42.0;
        let play_y = builds_y - 8.0 - play_height;
        (play_y, play_height, builds_y)
    } else {
        let play_y = (height * 0.52).max(230.0);
        (play_y, 58.0, play_y + 72.0)
    }
}

fn launcher_home_builds_height(height: f32) -> f32 {
    if height < 500.0 { 42.0 } else { 48.0 }
}

fn launcher_home_account_chip_vertical_layout(compact: bool) -> (f32, f32, f32, Option<f32>) {
    if compact {
        (42.0, 30.0, 48.0, None)
    } else {
        // Two 18-unit lines plus a 2-unit gap fit inside the 48-unit card.
        (38.0, 48.0, 43.0, Some(63.0))
    }
}

fn launcher_home_account_chip_layout(
    width: f32,
    left: f32,
    content_width: f32,
) -> Option<(f32, f32)> {
    if width < 390.0 {
        return None;
    }
    let chip_width = if width < 420.0 {
        100.0
    } else if width < 520.0 {
        126.0
    } else {
        154.0
    };
    // Place the account chip to the left of the menu trigger and keep it
    // inside the header card. Both surfaces remain separate tap targets.
    let card_right = left + content_width;
    let menu_left = width - 52.0;
    let x = (card_right - chip_width - 12.0).min(menu_left - 8.0 - chip_width);
    Some((x, chip_width))
}

fn launcher_home_progress_layout(height: f32) -> (f32, f32) {
    let (play_y, _, _) = launcher_home_button_layout(height);
    let label_y = (play_y - 28.0).max(196.0);
    (label_y, label_y + 14.0)
}

fn launcher_home_progress_fits(height: f32) -> bool {
    // At the shortest landscape sizes the profile card and Play action leave
    // no safe row for a separate progress label and bar.
    if height < 390.0 {
        return false;
    }
    let (label_y, bar_y) = launcher_home_progress_layout(height);
    let profile_bottom = 112.0 + launcher_home_profile_card_height(height);
    label_y >= profile_bottom + 4.0 && bar_y + 5.0 <= launcher_home_button_layout(height).0
}

fn launcher_home_profile_card_height(height: f32) -> f32 {
    if height < 390.0 { 52.0 } else { 92.0 }
}

fn launcher_build_actions_y(height: f32) -> f32 {
    // The persistent bottom navigation is present in both iPhone
    // orientations, including the 390 × 763 safe portrait viewport.
    height - 58.0 - 12.0 - 52.0
}

/// Exact action-bar geometry shared by the Builds renderer and pointer handler.
fn launcher_build_action_index(x: f32, left: f32, content_width: f32) -> Option<usize> {
    // Keep pointer hit regions identical to the five buttons drawn below.
    let gap = 8.0;
    let action_width = (content_width - gap * 4.0) / 5.0;
    (0..5).find(|index| {
        let start = left + *index as f32 * (action_width + gap);
        (start..=start + action_width).contains(&x)
    })
}

/// Keep Builds status copy above the bottom action bar, inside its reserved row.
fn launcher_profile_status_y(height: f32) -> f32 {
    launcher_build_actions_y(height) - 24.0
}

fn launcher_profile_visible_rows(height: f32, has_status: bool) -> usize {
    let list_top = launcher_profile_list_top(height);
    let card_height = launcher_profile_card_height(height);
    let row_step = card_height + 8.0;
    let status_space = if has_status { 24.0 } else { 0.0 };
    let available = (launcher_build_actions_y(height) - list_top - 8.0 - status_space).max(0.0);
    if available < card_height {
        0
    } else {
        1 + ((available - card_height) / row_step).floor() as usize
    }
}

/// Scrollbar thumb geometry for the Builds list. Returns (top, height).
fn launcher_profile_scrollbar_layout(
    height: f32,
    has_status: bool,
    total: usize,
    scroll: usize,
) -> Option<(f32, f32)> {
    let visible = launcher_profile_visible_rows(height, has_status).max(1);
    if total <= visible {
        return None;
    }
    let track_top = launcher_profile_list_top(height);
    let track_bottom = launcher_build_actions_y(height) - 12.0;
    let track_height = (track_bottom - track_top).max(24.0);
    let thumb_height = (track_height * visible as f32 / total as f32)
        .max(22.0)
        .min(track_height);
    let max_scroll = total.saturating_sub(visible);
    let progress = scroll.min(max_scroll) as f32 / max_scroll.max(1) as f32;
    Some((
        track_top + (track_height - thumb_height) * progress,
        thumb_height,
    ))
}

/// Compact, truthful profile metadata shown in the Builds list.
fn launcher_profile_summary(profile: &InstanceProfile, width: f32) -> String {
    let mods = profile.mods.len();
    let enabled = profile.mods.iter().filter(|item| item.enabled).count();
    if width < 360.0 {
        format!("RUST · {enabled}/{mods} MODS")
    } else if width < 440.0 {
        format!("HORIZON RUST · {enabled}/{mods} MODS")
    } else {
        format!(
            "HORIZON IOS · MC {} · {enabled}/{mods} MODS",
            profile.minecraft_version
        )
    }
}

fn launcher_builds_subtitle(count: usize, width: f32) -> String {
    if width < 360.0 {
        format!("Сборок: {count}")
    } else if width < 430.0 {
        format!("{count} сборок · Rust 26.3")
    } else {
        format!("{count} профилей запуска · Horizon Rust 26.3")
    }
}

/// Last valid first-row index for the current number of visible profile cards.
fn launcher_profile_max_scroll(total: usize, visible: usize) -> usize {
    total.saturating_sub(visible.max(1))
}

/// Clamp the first visible profile to the last complete page.
fn launcher_profile_scroll_limit(total: usize, visible: usize, scroll: usize) -> usize {
    scroll.min(launcher_profile_max_scroll(total, visible))
}

fn launcher_profile_name_character_limit(mode: ProfileNameMode) -> usize {
    if mode == ProfileNameMode::OfflineName {
        16
    } else {
        48
    }
}

/// Shared profile-name editor geometry. Keep the dialog, keyboard focus target,
/// and action hitboxes aligned across compact landscape and portrait layouts.
fn launcher_profile_name_dialog_layout(
    width: f32,
    height: f32,
    content_width: f32,
) -> (f32, f32, f32, f32, f32, f32) {
    let dialog_width = (content_width - 24.0).max(240.0).min(width - 16.0);
    let dialog_height = 156.0;
    let dialog_x = (width - dialog_width) / 2.0;
    let dialog_y = (height - dialog_height) / 2.0;
    let button_y = dialog_y + 112.0;
    let button_width = (dialog_width - 32.0) / 2.0;
    (
        dialog_x,
        dialog_y,
        dialog_width,
        dialog_height,
        button_y,
        button_width,
    )
}

fn launcher_profile_name_limit(content_width: f32) -> usize {
    if content_width < 360.0 {
        14
    } else if content_width < 440.0 {
        18
    } else {
        24
    }
}

/// Keep account labels and authentication errors within the visible card width.
fn launcher_account_text_limit(content_width: f32) -> usize {
    if content_width < 360.0 {
        34
    } else if content_width < 440.0 {
        46
    } else {
        64
    }
}

/// Keep Home resource status labels readable across compact and wide cards.
fn launcher_home_status_char_limit(content_width: f32) -> usize {
    if content_width < 320.0 {
        28
    } else if content_width < 380.0 {
        36
    } else if content_width < 480.0 {
        46
    } else {
        60
    }
}

fn launcher_clip_account_text(value: &str, content_width: f32) -> String {
    let limit = launcher_account_text_limit(content_width);
    let mut chars = value.chars();
    let clipped: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        format!("{clipped}…")
    } else {
        clipped
    }
}

/// Clip fixed-width account chips without silently cutting off the identity.
fn launcher_clip_label(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let clipped: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{clipped}…")
    } else {
        clipped
    }
}

/// Clip rendered labels against their actual glyph width, not an estimated
/// character count. This keeps Cyrillic and Latin labels aligned on every font.
fn launcher_clip_text_to_width(atlas: &HudAtlas, value: &str, max_width: f32) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    if launcher_clip_width(atlas, value) <= max_width {
        return value.to_owned();
    }

    let ellipsis = "…";
    if launcher_clip_width(atlas, ellipsis) > max_width {
        return String::new();
    }

    let mut clipped = String::new();
    for character in value.chars() {
        let mut candidate = clipped.clone();
        candidate.push(character);
        candidate.push_str(ellipsis);
        if launcher_clip_width(atlas, &candidate) > max_width {
            break;
        }
        clipped.push(character);
    }
    clipped.push_str(ellipsis);
    clipped
}

fn launcher_profile_row_text_layout(row_y: f32, compact: bool) -> (f32, f32) {
    if compact {
        // Keep both 18-unit lines in the 48-unit landscape card.
        (row_y + 5.0, row_y + 25.0)
    } else {
        (row_y + 23.0, row_y + 45.0)
    }
}

fn launcher_profile_row_index(
    y: f32,
    height: f32,
    scroll: usize,
    visible: usize,
    total: usize,
) -> Option<usize> {
    let list_top = launcher_profile_list_top(height);
    let card_height = launcher_profile_card_height(height);
    let card_step = card_height + 8.0;
    if y < list_top {
        return None;
    }
    let row = ((y - list_top) / card_step).floor() as usize;
    if row >= visible || y >= list_top + row as f32 * card_step + card_height {
        return None;
    }
    let index = scroll.saturating_add(row);
    (index < total).then_some(index)
}

fn launcher_mod_detail_button_y(height: f32) -> f32 {
    height - 58.0 - 12.0 - 42.0
}

fn launcher_mod_folder_button_y(height: f32) -> f32 {
    height - 58.0 - 6.0 - 26.0
}

fn launcher_mod_header_layout(height: f32) -> (f32, f32, f32, f32) {
    if height < 350.0 {
        // Compact landscape keeps the profile strip small enough for one mod row.
        (84.0, 22.0, 86.0, 108.0)
    } else {
        (88.0, 26.0, 92.0, 116.0)
    }
}

fn launcher_mod_list_top(height: f32) -> f32 {
    if height < 350.0 { 130.0 } else { 152.0 }
}

fn launcher_mod_row_height(height: f32) -> f32 {
    if height < 350.0 { 48.0 } else { 72.0 }
}

fn launcher_mod_row_text_layout(row_y: f32, compact: bool) -> (f32, f32) {
    if compact {
        // Two 18-unit lines in a 48-unit landscape card, with a 2-unit gap.
        (row_y + 5.0, row_y + 25.0)
    } else {
        (row_y + 20.0, row_y + 48.0)
    }
}

fn launcher_mod_visible_rows(height: f32) -> usize {
    // Compact landscape has room for exactly one readable mod card. The
    // generic capacity formula can otherwise count a partial second row.
    if height < 350.0 {
        return 1;
    }
    let list_top = launcher_mod_list_top(height);
    let row_height = launcher_mod_row_height(height);
    let row_gap = 8.0;
    let available = (launcher_mod_folder_button_y(height) - list_top - row_gap).max(0.0);
    ((available + row_gap) / (row_height + row_gap)).floor() as usize
}

fn launcher_mod_detail_visible_lines(height: f32) -> usize {
    let list_top = 142.0;
    let bottom = launcher_mod_detail_button_y(height) - 24.0;
    // Geist body copy uses an 18 HUD-unit line box, matching launcher_text.
    ((bottom - list_top).max(0.0) / 18.0).floor() as usize
}

fn launcher_offline_account_layout(height: f32) -> (f32, f32, f32, f32) {
    if height < 430.0 {
        // Compact landscape: title, nickname and CTA each get their own line.
        (86.0, 112.0, 134.0, 28.0)
    } else if height < 500.0 {
        (120.0, 136.0, 160.0, 34.0)
    } else {
        (124.0, 136.0, 160.0, 34.0)
    }
}

fn launcher_offline_account_heading_y(height: f32) -> f32 {
    if height < 430.0 { 90.0 } else { 104.0 }
}

fn launcher_account_layout(height: f32) -> (f32, f32, f32, f32) {
    if height < 350.0 {
        // Reserve a full 12 pt gap above the persistent bottom navigation even
        // at the shortest iPhone landscape safe viewport.
        let button_y = (height - 58.0 - 42.0 - 12.0).min(174.0);
        let section_y = button_y + 20.0;
        (section_y, section_y + 24.0, section_y + 40.0, button_y)
    } else if height < 430.0 {
        // Landscape phones use a single Microsoft action to keep all controls
        // inside the available vertical space without drawing hidden copy.
        let section_y: f32 = 188.0;
        let button_y = 188.0;
        (section_y, section_y + 24.0, section_y + 42.0, button_y)
    } else if height < 500.0 {
        let section_y = 222.0;
        let button_y = height - 58.0 - 42.0 - 12.0;
        (section_y, section_y + 24.0, section_y + 42.0, button_y)
    } else {
        let section_y = 236.0;
        (section_y, section_y + 26.0, section_y + 50.0, 316.0)
    }
}

/// Responsive vertical geometry for the two settings cards. Both drawing and
/// pointer handling use this helper so compact landscape screens remain usable.
/// Resolve one of the four Settings category tiles. The gaps between tiles
/// are deliberately non-interactive and match the rendered 8 px spacing.
fn launcher_settings_category_index(
    x: f32,
    y: f32,
    left: f32,
    content_width: f32,
    top: f32,
) -> Option<usize> {
    let gap = 8.0;
    let inset = 14.0;
    let tile_width = (content_width - inset * 2.0 - gap) / 2.0;
    let row_step = 30.0;
    let tile_height = 26.0;
    if y < top || y > top + row_step * 4.0 + tile_height {
        return None;
    }
    let row = ((y - top) / row_step).floor() as usize;
    if row >= 5 || y > top + row as f32 * row_step + tile_height {
        return None;
    }
    let first_left = left + inset;
    let second_left = first_left + tile_width + gap;
    if (first_left..=first_left + tile_width).contains(&x) {
        Some(row * 2)
    } else if (second_left..=second_left + tile_width).contains(&x) {
        Some(row * 2 + 1)
    } else {
        None
    }
}

fn launcher_settings_layout(height: f32) -> (f32, f32, f32, f32, f32) {
    if height < 280.0 {
        let card_height = 68.0;
        let game_card_y = 70.0;
        let game_button_y = game_card_y + 38.0;
        let resources_card_y = 142.0;
        let resources_button_y = resources_card_y + 38.0;
        (
            game_card_y,
            game_button_y,
            resources_card_y,
            resources_button_y,
            card_height,
        )
    } else if height < 350.0 {
        let card_height = 68.0;
        let game_card_y = 80.0;
        let game_button_y = game_card_y + 38.0;
        let resources_card_y = game_card_y + card_height + 4.0;
        let resources_button_y = resources_card_y + 38.0;
        (
            game_card_y,
            game_button_y,
            resources_card_y,
            resources_button_y,
            card_height,
        )
    } else if height >= 500.0 {
        // Ten category tiles use five complete rows. Keep the global settings
        // action below the fifth row and reserve a separate, taller resources
        // card so its hint never sits behind the install button.
        let card_height = 240.0;
        let game_card_y = 104.0;
        let game_button_y = game_card_y + 204.0;
        let resources_card_y = game_card_y + card_height + 12.0;
        let resources_button_y = resources_card_y + 76.0;
        (
            game_card_y,
            game_button_y,
            resources_card_y,
            resources_button_y,
            card_height,
        )
    } else {
        // Intermediate-height windows show a short explanation, then an action;
        // the old layout placed the explanation directly behind that button.
        let card_height = 100.0;
        let game_card_y = 80.0;
        let game_button_y = game_card_y + 68.0;
        let resources_card_y = game_card_y + card_height + 8.0;
        let resources_button_y = resources_card_y + 66.0;
        (
            game_card_y,
            game_button_y,
            resources_card_y,
            resources_button_y,
            card_height,
        )
    }
}

fn launcher_settings_resource_card_height(height: f32) -> f32 {
    if height >= 500.0 {
        112.0
    } else if height >= 350.0 {
        100.0
    } else {
        68.0
    }
}

/// Wrap a paragraph using the exact Geist/Pixelify width model used by the
/// launcher renderer. Long file names and capability identifiers are split
/// rather than clipped at the right edge of a narrow phone viewport.
fn launcher_wrap_text(atlas: &HudAtlas, value: &str, max_width: f32) -> Vec<String> {
    if max_width <= 0.0 {
        return Vec::new();
    }

    let mut lines = Vec::new();
    for paragraph in value.lines() {
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let mut chunks = Vec::new();
            let mut chunk = String::new();
            for character in word.chars() {
                let mut candidate = chunk.clone();
                candidate.push(character);
                if !chunk.is_empty() && launcher_clip_width(atlas, &candidate) > max_width {
                    chunks.push(std::mem::take(&mut chunk));
                    chunk.push(character);
                } else {
                    chunk = candidate;
                }
            }
            if !chunk.is_empty() {
                chunks.push(chunk);
            }

            for part in chunks {
                if current.is_empty() {
                    current = part;
                    continue;
                }
                let candidate = format!("{current} {part}");
                if launcher_clip_width(atlas, &candidate) <= max_width {
                    current = candidate;
                } else {
                    lines.push(std::mem::take(&mut current));
                    current = part;
                }
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    lines
}

fn local_mod_detail_lines(
    item: &horizon_client::mod_list::LocalMod,
    atlas: &HudAtlas,
    width: f32,
) -> Vec<String> {
    let mut lines = Vec::new();
    for line in [
        format!("Файл: {}", item.file_name),
        format!("Сторона: {}", item.side),
        "Описание:".to_owned(),
    ] {
        lines.extend(launcher_wrap_text(atlas, &line, width));
    }
    let description = if item.description.trim().is_empty() {
        "Описание не указано."
    } else {
        item.description.trim()
    };
    lines.extend(launcher_wrap_text(atlas, description, width));
    lines.extend(launcher_wrap_text(
        atlas,
        "Запрашиваемые разрешения:",
        width,
    ));
    if item.capabilities.is_empty() {
        lines.extend(launcher_wrap_text(
            atlas,
            "Нет дополнительных разрешений.",
            width,
        ));
    } else {
        for capability in &item.capabilities {
            lines.extend(launcher_wrap_text(atlas, &format!("- {capability}"), width));
        }
    }
    lines
}

#[derive(Default)]
pub(super) struct StartupMenu {
    title: Option<Title>,
    options: OptionsUi,
    options_open: bool,
    /// The credits from Credits & Attribution, and their last frame.
    win: Option<(horizon_client::win_screen::WinScreen, Instant)>,
    root: PathBuf,
    /// Stable shared Documents/resources path; `root` may later become a pack overlay cache.
    resources_root: PathBuf,
    cursor: (f32, f32),
    pointer: (f64, f64),
    modifiers: ModifiersState,
    physical_keys: HashSet<KeyCode>,
    dragging: bool,
    clipboard: SystemClipboard,
    selection: AppendSelection,
    pub pending: Option<PendingWorldEntry>,
    pub reload_packs: bool,
    pub perf: horizon_client::telemetry::Session,
    profile_store: Option<ProfileStore>,
    profiles: Vec<InstanceProfile>,
    selected_profile: Option<String>,
    profiles_open: bool,
    launcher_page: LauncherPage,
    /// Whether the Pojav-style navigation drawer is open.
    launcher_sidebar_open: bool,
    /// First profile shown in the scrollable list.
    profile_scroll: usize,
    /// Active inline rename editor for the selected profile.
    profile_name_edit: Option<String>,
    profile_name_mode: ProfileNameMode,
    profile_error: Option<String>,
    pending_delete_profile: Option<String>,
    pending_mod_toggle: Option<String>,
    /// A second explicit tap is required before deleting an installed local package.
    pending_mod_delete: Option<String>,
    mod_details_scroll: usize,
    local_mods: Vec<horizon_client::mod_list::LocalMod>,
    local_mods_profile: Option<String>,
    local_mod_scroll: usize,
    #[cfg(target_os = "ios")]
    pending_mod_import_dir: Option<PathBuf>,
    #[cfg(target_os = "ios")]
    account_sign_in: Option<horizon_account::SignIn>,
    #[cfg(target_os = "ios")]
    account_error: Option<String>,
    resource_install: Option<Receiver<ResourceInstallMessage>>,
    resource_install_status: Option<String>,
    resource_restart_required: bool,
}

impl StartupMenu {
    fn refresh_local_mods(&mut self, settings: &Settings) {
        let Some(id) = self.selected_profile.clone() else {
            self.pending_mod_toggle = None;
            self.pending_mod_delete = None;
            self.local_mods.clear();
            self.local_mods_profile = None;
            self.local_mod_scroll = 0;
            return;
        };
        let Some(store) = self.profile_store.as_ref() else {
            self.local_mods.clear();
            self.local_mods_profile = Some(id);
            self.profile_error = Some("Хранилище сборок недоступно.".into());
            self.local_mod_scroll = 0;
            self.pending_mod_toggle = None;
            self.pending_mod_delete = None;
            self.mod_details_scroll = 0;
            return;
        };
        let dir = match store.mods_dir(&id) {
            Ok(dir) => dir,
            Err(error) => {
                self.local_mods.clear();
                self.local_mods_profile = Some(id);
                self.profile_error = Some(format!("Не удалось открыть папку модов: {error}"));
                self.local_mod_scroll = 0;
                self.pending_mod_toggle = None;
                self.pending_mod_delete = None;
                self.mod_details_scroll = 0;
                return;
            }
        };
        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.local_mods.clear();
            self.local_mods_profile = Some(id);
            self.profile_error = Some(format!("Не удалось создать папку модов: {error}"));
            self.local_mod_scroll = 0;
            self.pending_mod_toggle = None;
            self.pending_mod_delete = None;
            self.mod_details_scroll = 0;
            return;
        }
        self.local_mods = horizon_client::mod_list::discover_local(&dir, &settings.mods);
        self.local_mods_profile = Some(id);
        self.local_mod_scroll = 0;
        self.pending_mod_toggle = None;
        self.pending_mod_delete = None;
        self.mod_details_scroll = 0;
    }

    fn start_resource_install(&mut self) {
        if self.resource_install.is_some() {
            self.resource_install_status = Some("Установка уже выполняется.".into());
            return;
        }
        if self.selected_profile.is_none() {
            self.resource_install_status = Some("Сначала выберите сборку.".into());
            return;
        }
        if self.resource_restart_required {
            self.resource_install_status =
                Some("Ресурсы уже установлены. Перезапустите приложение.".into());
            return;
        }
        if horizon_client::runtime_archive::validate_resource_root(&self.resources_root).is_ok() {
            self.resource_install_status =
                Some("Игровые ресурсы Minecraft 26.3 уже установлены и прошли проверку.".into());
            return;
        }
        // self.root is the shared Documents/resources path. Do not use
        // current_dir(): the profile manager changes it to instances/<id>/.
        let resources_parent = match self.resources_root.parent() {
            Some(path) => path.to_path_buf(),
            None => {
                self.resource_install_status =
                    Some("Не удалось определить общую папку ресурсов.".into());
                return;
            }
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        match std::thread::Builder::new().name("horizon-resource-install".into()).spawn(move || {
            let progress_sender = sender.clone();
            let result = horizon_client::runtime_archive::install_pinned_github_release_resources_with_progress(
                resources_parent,
                move |stage, completed, total| {
                    let _ = progress_sender.send(ResourceInstallMessage::Progress {
                        stage,
                        completed,
                        total,
                    });
                },
            );
            let _ = sender.send(ResourceInstallMessage::Finished(result));
        }) {
            Ok(handle) => {
                self.resource_install = Some(receiver);
                self.resource_install_status = Some("Загрузка архива 26.3.3.zip и проверка SHA-256…".into());
                // The receiver indicates completion; retain the worker only until
                // it finishes so a panic/disconnect is surfaced by poll_resource_install.
                drop(handle);
            }
            Err(error) => self.resource_install_status = Some(format!("Не удалось запустить установщик: {error}")),
        }
    }

    fn poll_resource_install(&mut self) {
        let mut finished = None;
        if let Some(receiver) = self.resource_install.as_ref() {
            loop {
                match receiver.try_recv() {
                    Ok(ResourceInstallMessage::Progress {
                        stage,
                        completed,
                        total,
                    }) => {
                        let mib = 1024.0 * 1024.0;
                        let percent = if total == 0 {
                            100.0
                        } else {
                            completed as f64 * 100.0 / total as f64
                        };
                        self.resource_install_status = Some(match stage {
                            horizon_client::runtime_archive::InstallStage::Download => format!(
                                "Загрузка ресурсов: {percent:.1}% · {:.0}/{:.0} МБ",
                                completed as f64 / mib,
                                total as f64 / mib,
                            ),
                            horizon_client::runtime_archive::InstallStage::Extract => format!(
                                "Распаковка ресурсов: {percent:.1}% · {:.0}/{:.0} МБ",
                                completed as f64 / mib,
                                total as f64 / mib,
                            ),
                        });
                    }
                    Ok(ResourceInstallMessage::Finished(result)) => {
                        finished = Some(result);
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        finished = Some(Err("Установщик завершился неожиданно.".into()));
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                }
            }
        }
        if let Some(result) = finished {
            self.resource_install = None;
            self.resource_install_status = Some(match result {
                Ok(_) => {
                    self.resource_restart_required = true;
                    "Загрузка и установка завершены. Перезапустите приложение.".into()
                }
                Err(error) => format!("Ошибка: {}", error.chars().take(100).collect::<String>()),
            });
        }
    }

    pub fn new(options: &Options, pack_error: Option<&str>) -> Result<Self> {
        // An iOS app launch must always land in the launcher. Quick-play
        // arguments are retained for desktop/CLI use, but must never bypass
        // the mobile launcher's explicit Play action.
        let pending = if cfg!(target_os = "ios") {
            None
        } else if let Some(address) = &options.server {
            Some(PendingWorldEntry::Server {
                address: address.clone(),
                // Filled from the selected profile after its ID is resolved below.
                name: options
                    .player_name
                    .clone()
                    .unwrap_or_else(|| "Player".into()),
                cookies: None,
            })
        } else {
            options
                .world
                .as_ref()
                .map(|folder| PendingWorldEntry::Local {
                    folder: folder.clone(),
                    name: None,
                    seed: Some(options.seed),
                    creative: options.creative,
                    create: None,
                })
        };
        let mut menu = Self {
            pending,
            ..Default::default()
        };
        menu.root = options.resources.clone();
        menu.resources_root = options.resources.clone();
        let profile_root = std::env::current_dir()?;
        let store = ProfileStore::new(profile_root);
        let mut profiles = store.list().map_err(std::io::Error::other)?;
        if profiles.is_empty() {
            let profile = store
                .create("Моя сборка", "26.3")
                .map_err(std::io::Error::other)?;
            // First launch after the profile migration: preserve the old global
            // game data by copying it into the initial profile. The old files
            // remain untouched in Documents, alongside shared resources.
            store
                .migrate_legacy_data(&profile.id)
                .map_err(std::io::Error::other)?;
            profiles.push(profile);
        }
        let selected = store
            .selected_id()
            .map_err(std::io::Error::other)?
            .filter(|id| profiles.iter().any(|profile| &profile.id == id))
            .or_else(|| profiles.first().map(|profile| profile.id.clone()));
        if let Some(id) = &selected {
            store.select(id).map_err(std::io::Error::other)?;
            if let Some(PendingWorldEntry::Server { name, .. }) = &mut menu.pending {
                let profile_dir = store.game_dir(id).map_err(std::io::Error::other)?;
                *name = options.player_name_in(&profile_dir);
            }
        }
        menu.profile_store = Some(store);
        menu.profiles = profiles;
        menu.selected_profile = selected;
        menu.profiles_open = true;
        menu.launcher_page = LauncherPage::Home;
        if let Some(error) = pack_error {
            menu.options.open_at(false, Page::Packs);
            menu.options.resource_error = Some(error.to_owned());
            menu.options_open = true;
        }
        if menu.pending.is_some() {
            menu.perf.world_opening();
        }
        Ok(menu)
    }

    /// Settings for the selected profile, loaded before the resource worker starts.
    /// This keeps resource-pack and mod selection in sync with the profile that will launch.
    pub(super) fn selected_settings(&self) -> Result<Settings> {
        let (Some(store), Some(id)) = (&self.profile_store, &self.selected_profile) else {
            return Ok(Settings::default());
        };
        let path = store.options_path(id).map_err(std::io::Error::other)?;
        Ok(Settings::load(&path))
    }

    pub(super) fn selected_game_dir(&self) -> Result<PathBuf> {
        if let (Some(store), Some(id)) = (&self.profile_store, &self.selected_profile) {
            let path = store.game_dir(id).map_err(std::io::Error::other)?;
            return Ok(path);
        }
        Ok(std::env::current_dir()?)
    }

    fn selected_game_path(&self, name: &str) -> Option<PathBuf> {
        let (store, id) = (
            self.profile_store.as_ref()?,
            self.selected_profile.as_deref()?,
        );
        store.game_path(id, name).ok()
    }

    pub(super) fn set_root(
        &mut self,
        root: PathBuf,
        vanilla_root: &std::path::Path,
        settings: &Settings,
    ) {
        horizon_client::ui::load_metadata(&root);
        // Resource packs are overlays and may not contain Minecraft's own
        // language files. Load vanilla first, then the selected overlay.
        let vanilla_root = vanilla_root.to_path_buf();
        horizon_client::lang::set(horizon_client::lang::Language::load(
            &[&vanilla_root, &root],
            &settings.language,
        ));
        self.root = root;
        if self.title.is_none() {
            let mut title = Title::new(
                std::env::current_dir().unwrap_or_default().join("saves"),
                &self.root,
            );
            title.last_server = settings.file.string("lastServer");
            self.title = Some(title);
        }
    }

    /// Switches the process to the selected instance only after the
    /// resource worker has stopped using the shared game directory.
    pub(super) fn activate_selected_profile(&mut self, settings: &mut Settings) -> Result<()> {
        if let (Some(store), Some(id)) = (&self.profile_store, &self.selected_profile) {
            let profile_dir = store.game_dir(id).map_err(std::io::Error::other)?;
            let saves_dir = profile_dir.join("saves");
            match std::fs::symlink_metadata(&saves_dir) {
                Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                    return Err(Box::new(std::io::Error::other(
                        "The selected profile saves path is not a regular directory.",
                    )));
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    std::fs::create_dir(&saves_dir)?;
                }
                Err(error) => return Err(error.into()),
            }
            std::env::set_current_dir(&profile_dir)?;
            *settings = Settings::load(&profile_dir.join("options.txt"));
            self.title = Some(Title::new(profile_dir.join("saves"), &self.root));
            if let Some(title) = &mut self.title {
                title.last_server = settings.file.string("lastServer");
            }
        }
        Ok(())
    }

    pub(super) fn handoff(&mut self, game: &mut Game<'_>) {
        game.title = self.title.take();
        game.pending_entry = self.pending.take();
        game.cursor = self.cursor;
        game.modifiers = self.modifiers;
        game.physical_keys = std::mem::take(&mut self.physical_keys);
        game.clipboard = std::mem::take(&mut self.clipboard);
        game.text_selection = std::mem::take(&mut self.selection);
        game.perf = std::mem::take(&mut self.perf);
        // Preserve an existing resource-error screen opened by start_game.
        if self.options_open {
            let resource_error = game.ui.options.resource_error.take();
            game.ui.options = std::mem::take(&mut self.options);
            game.ui.options.resource_error =
                game.ui.options.resource_error.take().or(resource_error);
            game.screen = Screen::Options;
            game.options_from_title = true;
            game.dragging = self.dragging;
        }
    }

    fn queue_entry(&mut self, action: Action, player_name: String) {
        let entry = match action {
            Action::Play { folder } => PendingWorldEntry::Local {
                folder,
                name: None,
                seed: None,
                creative: false,
                create: None,
            },
            Action::Create {
                folder,
                name,
                seed,
                creative,
                options,
            } => PendingWorldEntry::Local {
                folder,
                name: Some(name),
                seed,
                creative,
                create: Some(Box::new(options)),
            },
            Action::Connect { address } => PendingWorldEntry::Server {
                address,
                name: player_name,
                cookies: None,
            },
            _ => return,
        };
        self.pending = Some(entry);
        self.perf.world_opening();
    }

    fn shortcut(&mut self, event: &KeyEvent) -> Option<clipboard::EditShortcut> {
        let edit = if cfg!(target_os = "macos") {
            self.modifiers.super_key()
        } else {
            self.modifiers.control_key()
        };
        clipboard::edit_shortcut(
            clipboard::shortcut_letter(&event.logical_key, event.physical_key),
            edit,
            self.modifiers.shift_key(),
            self.modifiers.alt_key(),
        )
    }

    fn title_key(&mut self, event: &KeyEvent) {
        let shortcut = self.shortcut(event);
        let Some(title) = &mut self.title else { return };
        if let Some(shortcut) = shortcut {
            if title.has_caret_field() {
                title.field_shortcut(shortcut, &mut self.clipboard);
            } else if let Some((id, value, max)) = title.focused_field()
                && self
                    .selection
                    .apply(id, value, shortcut, &mut self.clipboard, |v, t| {
                        clipboard::append_limited(v, t, max)
                    })
            {
                title.search_changed();
            }
            return;
        }
        match event.physical_key {
            PhysicalKey::Code(KeyCode::Escape) => title.escape(),
            PhysicalKey::Code(KeyCode::F5) => title.refresh_servers(),
            PhysicalKey::Code(KeyCode::Tab) => title.tab(),
            PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) => title.confirm_edit(),
            PhysicalKey::Code(
                key @ (KeyCode::Backspace
                | KeyCode::Delete
                | KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::Home
                | KeyCode::End),
            ) if title.has_caret_field() => {
                title.field_key(
                    key,
                    self.modifiers.control_key(),
                    self.modifiers.shift_key(),
                );
            }
            _ => {
                let cleared = !title.has_caret_field()
                    && title
                        .focused_field()
                        .is_some_and(|(id, value, _)| self.selection.take(id, value));
                if cleared {
                    title.search_changed();
                }
                if event.physical_key == PhysicalKey::Code(KeyCode::Backspace) {
                    if !cleared {
                        title.backspace();
                    }
                } else if let Some(text) = &event.text {
                    title.type_text(text);
                }
            }
        }
    }
}

/// Loads only the self-contained launcher UI. On iOS this is the first stage:
/// opening the app must not download or require Minecraft's game resources.
#[cfg(target_os = "ios")]
pub(super) fn spawn_launcher_loader(
    vanilla_root: &std::path::Path,
) -> Result<(Receiver<LoaderMsg>, JoinHandle<()>)> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let vanilla_root = vanilla_root.to_path_buf();
    let handle = std::thread::Builder::new()
        .name("launcher-ui-loader".into())
        .spawn(move || match super::UiResources::load_launcher() {
            Ok(gui) => {
                let _ = sender.send(LoaderMsg::Ui(gui, vanilla_root));
                let _ = sender.send(LoaderMsg::MenuReady);
            }
            Err(error) => {
                let _ = sender.send(LoaderMsg::Done(Err(error.to_string())));
            }
        })?;
    Ok((receiver, handle))
}

/// Each generation has its own channel and progress. Pack changes wait for the
/// old tail before starting another generation, including cache/global writes.
pub(super) fn spawn_loader(
    options: &Options,
    settings: &Settings,
    vanilla_root: &std::path::Path,
    game_dir: &std::path::Path,
    started: Instant,
    progress: &Progress,
) -> Result<(Receiver<LoaderMsg>, JoinHandle<()>)> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let settings = settings.clone();
    let vanilla_root = vanilla_root.to_path_buf();
    let game_dir = game_dir.to_path_buf();
    let dev_mods = options.dev_mods.clone();
    let progress = progress.clone();
    let handle = std::thread::Builder::new()
        .name("resource-loader".into())
        .spawn(move || {
            let mut pack_error = None;
            // On iOS this worker starts only after the player presses Play.
            // Keep the already-visible launcher UI on screen while the first-run
            // archive is downloaded and verified. Desktop startup remains unchanged.
            #[cfg(target_os = "ios")]
            if let Err(error) =
                super::ensure_ios_runtime_resources_with_progress(&vanilla_root, Some(&progress))
            {
                let _ = sender.send(LoaderMsg::InstallFailed(error.to_string()));
                return;
            }

            let root =
                packs::startup_root_at(&vanilla_root, &settings.resource_packs, &[], &game_dir)
                    .unwrap_or_else(|error| {
                        pack_error = Some(error.to_string());
                        vanilla_root.clone()
                    });
            let root = mods::content_root_at(&root, &settings.mods.enabled, &dev_mods, &game_dir);
            let result = load_resources(
                root,
                &vanilla_root,
                &settings,
                started,
                true,
                &progress,
                &mut |gui, root| {
                    let _ = sender.send(LoaderMsg::Ui(gui, root.to_path_buf()));
                },
            )
            .map(|mut loaded| {
                loaded.pack_error = loaded.pack_error.or(pack_error);
                loaded
            })
            .map_err(|error| error.to_string());
            let _ = sender.send(LoaderMsg::Done(result));
        })?;
    Ok((receiver, handle))
}

impl Loading {
    /// Start the core game-resource stage only after an explicit Play action.
    /// The launcher remains visible and usable until the game data is ready.
    #[cfg(target_os = "ios")]
    pub(super) fn start_game_resources(&mut self) -> Result<()> {
        if self.game_loading_started {
            return Ok(());
        }
        if self.menu.selected_profile.is_none() {
            self.menu.resource_install_status =
                Some("Сначала создайте или выберите сборку.".into());
            return Ok(());
        }
        let options = self
            .options
            .as_ref()
            .ok_or("launcher options are unavailable")?;
        let game_dir = self.menu.selected_game_dir()?;
        self.progress = Progress::new();
        let (receiver, handle) = spawn_loader(
            options,
            &self.settings,
            &self.vanilla_root,
            &game_dir,
            self.started,
            &self.progress,
        )?;
        self.receiver = receiver;
        self.handle = Some(handle);
        self.menu_ready = false;
        self.game_loading_started = true;
        self.menu.resource_install_status = Some("Подготовка игровых ресурсов…".into());
        Ok(())
    }

    pub(super) fn poll_menu_resources(&mut self) -> Result<()> {
        // The lightweight launcher stage has finished. There is deliberately no
        // core loader to poll until the player presses Play.
        if self.menu_ready && !self.game_loading_started {
            return self.restart_menu_resources();
        }
        if self.loaded.is_none() {
            loop {
                match self.receiver.try_recv() {
                    Ok(LoaderMsg::Ui(gui, root)) => self.set_ui(gui, root),
                    Ok(LoaderMsg::MenuReady) => {
                        self.menu_ready = true;
                        if let Some(handle) = self.handle.take() {
                            handle.join().map_err(|_| "launcher UI loader panicked")?;
                        }
                        break;
                    }
                    Ok(LoaderMsg::InstallFailed(error)) => {
                        self.menu_ready = true;
                        self.game_loading_started = false;
                        self.menu.profiles_open = true;
                        self.menu.launcher_page = LauncherPage::Home;
                        self.menu.resource_install_status =
                            Some(format!("Не удалось загрузить ресурсы: {error}"));
                        if let Some(handle) = self.handle.take() {
                            handle.join().map_err(|_| "resource installer panicked")?;
                        }
                        break;
                    }
                    Ok(LoaderMsg::Done(result)) => {
                        self.menu_ready = false;
                        self.loaded = Some(result);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        if let Some(handle) = self.handle.take() {
                            let _ = handle.join();
                        }
                        return Err("resource loader stopped before finishing".into());
                    }
                }
            }
        }
        self.restart_menu_resources()
    }
    pub(super) fn apply_menu_settings(&mut self) {
        if let Some(renderer) = &mut self.renderer {
            renderer.gamma = self.settings.gamma;
            renderer.set_present_mode(self.settings.vsync, self.settings.horizon.present_mode);
        }
        horizon_client::hud::GUI_SCALE.store(self.settings.gui_scale, Ordering::Relaxed);
        if let Some(gui) = &mut self.gui {
            gui.atlas.font.uniform = self.settings.force_unicode;
            gui.atlas.font.japanese = self.settings.japanese_glyphs;
        }
        if let Some(window) = &self.window
            && let Some(want) = self.fullscreen.request(self.settings.fullscreen)
        {
            window.set_fullscreen(want.then_some(winit::window::Fullscreen::Borderless(None)));
        }
        self.update_menu_cursor();
    }

    fn update_menu_cursor(&mut self) {
        let batch = HudBatch::new(self.menu_size());
        let mut cursor = (
            self.menu.pointer.0 as f32 / batch.scale,
            self.menu.pointer.1 as f32 / batch.scale,
        );
        if self.menu.profiles_open && !self.menu.options_open && self.menu.pending.is_none() {
            let [top, left, _, _] = self.launcher_safe_insets(&batch);
            cursor.0 -= left;
            cursor.1 -= top;
        }
        self.menu.cursor = cursor;
    }

    /// Safe-area insets in the exact coordinate system used by launcher layout.
    fn launcher_safe_insets(&self, batch: &HudBatch) -> [f32; 4] {
        #[cfg(target_os = "ios")]
        if let Some(window) = &self.window {
            let points = horizon_ios::safe_area_insets(super::ui_view_controller(window));
            return launcher_safe_insets_to_hud(points, window.scale_factor() as f32, batch.scale);
        }
        let _ = batch;
        [0.0; 4]
    }

    /// A temporary logical viewport for launcher drawing and hit-testing.
    fn launcher_layout_batch(&self) -> HudBatch {
        let mut batch = HudBatch::new(self.menu_size());
        let [top, left, bottom, right] = self.launcher_safe_insets(&batch);
        batch.width = (batch.width - left - right).max(1.0);
        batch.height = (batch.height - top - bottom).max(1.0);
        batch
    }

    fn menu_size(&self) -> [u32; 2] {
        self.renderer
            .as_ref()
            .map_or([1280, 720], |r| [r.config.width, r.config.height])
    }

    fn save_menu_address(&mut self) {
        if self
            .menu
            .title
            .as_ref()
            .is_some_and(|title| title.last_server != self.settings.file.string("lastServer"))
        {
            self.save_menu_settings();
        }
    }

    fn save_menu_settings(&mut self) {
        if let Some(title) = &self.menu.title {
            self.settings.file.set(
                "lastServer",
                horizon_client::options_file::V::Str(title.last_server.clone()),
            );
        }
        let path = self
            .menu
            .selected_game_path("options.txt")
            .unwrap_or_else(Game::options_path);
        self.settings.save(&path);
    }

    fn open_menu_options(&mut self, page: Page) {
        self.menu.options.open_at(false, page);
        self.menu.options.languages =
            horizon_client::lang::available(&[&self.vanilla_root, &self.menu.root]);
        let game_dir = self.menu.selected_game_dir().unwrap_or_default();
        self.menu.options.pack_infos = packs::pack_infos_at(&self.vanilla_root, &game_dir);
        self.menu.options.pack_selection = self.settings.resource_packs.clone();
        self.menu.options.pack_screen = None;
        self.menu.options_open = true;
    }

    fn menu_option_events(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Changed => {
                    self.save_menu_settings();
                    self.apply_menu_settings();
                }
                Event::Close if self.menu.options.resource_error.is_some() => {}
                Event::Close => {
                    self.menu.options_open = false;
                    self.menu.dragging = false;
                    self.save_menu_settings();
                }
                Event::Language(code) => {
                    horizon_client::lang::set(horizon_client::lang::Language::load(
                        &[&self.vanilla_root, &self.menu.root],
                        &code,
                    ));
                    self.save_menu_settings();
                }
                Event::Packs(_) => {
                    self.save_menu_settings();
                    self.menu.reload_packs = true;
                }
                Event::OpenPackFolder => {
                    let dir = self
                        .menu
                        .selected_game_path("resourcepacks")
                        .unwrap_or_else(packs::packs_dir);
                    let _ = std::fs::create_dir_all(&dir);
                    packs::open_folder(&dir);
                }
                Event::OpenModFolder => {
                    let dir = self
                        .menu
                        .selected_game_path(horizon_client::mod_list::DIR)
                        .unwrap_or_else(|| {
                            Game::options_path().with_file_name(horizon_client::mod_list::DIR)
                        });
                    let _ = std::fs::create_dir_all(&dir);
                    packs::open_folder(&dir);
                }
                // The account screen needs the game: its options open once it has loaded.
                Event::Account => {}
                Event::ListShaderPacks => {
                    let dir = self
                        .menu
                        .selected_game_path(horizon_client::shader_pack_list::DIR)
                        .unwrap_or_else(Game::shader_packs_dir);
                    self.settings.shader_packs = horizon_client::shader_pack_list::scan(&dir);
                }
                Event::ShaderPack => self.save_menu_settings(),
                Event::OpenShaderPackFolder => {
                    let dir = self
                        .menu
                        .selected_game_path(horizon_client::shader_pack_list::DIR)
                        .unwrap_or_else(Game::shader_packs_dir);
                    let _ = std::fs::create_dir_all(&dir);
                    packs::open_folder(&dir);
                }
                Event::Credits => {
                    if let Some(gui) = &self.gui {
                        let name = self.options.as_ref().map_or_else(
                            || horizon_client::offline_name::generate(0),
                            Options::player_name,
                        );
                        let screen = horizon_client::win_screen::WinScreen::new(
                            false,
                            &self.menu.root,
                            &name,
                            &gui.atlas.font,
                        );
                        self.menu.win = Some((screen, Instant::now()));
                    }
                }
                // Mods' settings pages open only in a running game.
                Event::ModSettings(_) | Event::NativeButton(..) => {}
                // The startup menu runs before the game opens a control socket.
                Event::ButtonClick | Event::CopyAgentDetails => {}
            }
        }
    }

    fn menu_options_click(&mut self, drag: bool, right: bool) {
        let size = self.menu_size();
        let batch = HudBatch::new(size);
        let Some(gui) = &self.gui else { return };
        let events = self.menu.options.click(
            &mut self.settings,
            &gui.atlas,
            self.menu.cursor.0,
            self.menu.cursor.1,
            (batch.width, batch.height),
            [size[0] as i32, size[1] as i32],
            drag,
            right,
        );
        self.menu_option_events(events);
    }

    fn menu_action(&mut self, event_loop: &ActiveEventLoop, action: Action) {
        match action {
            Action::Quit => event_loop.exit(),
            Action::Options => self.open_menu_options(Page::Main),
            Action::Accessibility => self.open_menu_options(Page::Accessibility),
            Action::Language => self.open_menu_options(Page::Language),
            action => {
                let game_dir = self.menu.selected_game_dir().unwrap_or_default();
                let name = self
                    .options
                    .as_ref()
                    .map_or_else(|| "Player".into(), |o| o.player_name_in(&game_dir));
                self.menu.queue_entry(action, name);
            }
        }
        self.save_menu_address();
    }
    pub(super) fn menu_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: WindowEvent,
    ) -> Result<()> {
        // Profile settings and the selected game directory are captured by the
        // worker. Lock launcher navigation until that worker finishes so the
        // handoff cannot switch to a different profile mid-load.
        if self.game_loading_started
            && !matches!(
                &event,
                WindowEvent::CloseRequested
                    | WindowEvent::Resized(_)
                    | WindowEvent::RedrawRequested
                    | WindowEvent::Focused(false)
            )
        {
            return Ok(());
        }
        if let WindowEvent::KeyboardInput { event, .. } = &event
            && let PhysicalKey::Code(key) = event.physical_key
        {
            if event.state == ElementState::Pressed {
                self.menu.physical_keys.insert(key);
            } else {
                self.menu.physical_keys.remove(&key);
            }
        }
        match event {
            WindowEvent::CloseRequested => {
                self.save_menu_settings();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(size.width, size.height);
                }
                self.apply_menu_settings();
            }
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::ModifiersChanged(modifiers) => self.menu.modifiers = modifiers.state(),
            WindowEvent::Focused(false) => {
                self.menu.modifiers = ModifiersState::empty();
                self.menu.physical_keys.clear();
                self.menu.dragging = false;
                if let Some(title) = &mut self.menu.title {
                    title.release();
                    title.release_field();
                }
                let events = self.menu.options.release();
                self.menu_option_events(events);
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && self.menu.pending.is_some() =>
            {
                if event.physical_key == PhysicalKey::Code(KeyCode::Escape) {
                    self.menu.pending = None;
                    self.menu.perf.cancel_world_opening();
                }
            }
            _ if self.gui.is_none() || self.menu.pending.is_some() => {}
            WindowEvent::KeyboardInput { event, .. } if self.menu.win.is_some() => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let pressed = event.state == ElementState::Pressed;
                    if code == KeyCode::Escape && pressed {
                        self.menu.win = None;
                    } else if let Some(key) = horizon_client::win_screen::Key::from_code(code)
                        && let Some((win, _)) = &mut self.menu.win
                    {
                        win.key(key, pressed);
                    }
                }
            }
            WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. }
                if self.menu.win.is_some() => {}
            WindowEvent::CursorMoved { position, .. } => {
                self.menu.pointer = (position.x, position.y);
                self.update_menu_cursor();
                if self.menu.options_open && self.menu.dragging {
                    self.menu_options_click(true, false);
                } else if let Some(title) = &mut self.menu.title {
                    let size = self
                        .renderer
                        .as_ref()
                        .map_or([1280, 720], |r| [r.config.width, r.config.height]);
                    let b = HudBatch::new(size);
                    title.drag(self.menu.cursor, (b.width, b.height));
                    title.drag_field(&self.gui.as_ref().unwrap().atlas, self.menu.cursor.0);
                }
            }
            WindowEvent::MouseInput { state, button, .. } if self.menu.options_open => {
                if state == ElementState::Pressed && self.menu.options.selected_key.is_some() {
                    let events = self.menu.options.bind_mouse(&mut self.settings, button);
                    self.menu_option_events(events);
                } else if matches!(button, MouseButton::Left | MouseButton::Right) {
                    if state == ElementState::Pressed {
                        self.menu.dragging = button == MouseButton::Left;
                        self.menu_options_click(false, button == MouseButton::Right);
                    } else if button == MouseButton::Left {
                        self.menu.dragging = false;
                        let events = self.menu.options.release();
                        self.menu_option_events(events);
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if self.menu.profiles_open => {
                if state == ElementState::Pressed {
                    // Tapping anywhere outside the active editor dismisses the
                    // iOS software keyboard without discarding the text. A
                    // second tap can reopen it from the edit action.
                    if self.menu.profile_name_edit.is_some() {
                        self.profile_name_dialog_click();
                    } else {
                        self.profile_manager_click();
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let batch = HudBatch::new(self.menu_size());
                if let (Some(title), Some(gui)) = (&mut self.menu.title, &self.gui) {
                    if state == ElementState::Released {
                        title.release();
                        title.release_field();
                    } else {
                        let (action, _) = title.click(
                            self.menu.cursor.0,
                            self.menu.cursor.1,
                            (batch.width, batch.height),
                        );
                        title.press_field(
                            &gui.atlas,
                            self.menu.cursor,
                            (batch.width, batch.height),
                            self.menu.modifiers.shift_key(),
                        );
                        title.press_rules(
                            &gui.atlas,
                            self.menu.cursor,
                            (batch.width, batch.height),
                        );
                        self.menu_action(event_loop, action);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let raw = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => (p.y / 30.0) as f32,
                };
                let amount = if self.settings.discrete_scroll {
                    horizon_client::mouse::java_signum(f64::from(raw)) as f32
                } else {
                    raw
                } * self.settings.mouse_wheel_sensitivity;
                let batch = if self.menu.profiles_open && !self.menu.options_open {
                    self.launcher_layout_batch()
                } else {
                    HudBatch::new(self.menu_size())
                };
                if self.menu.options_open {
                    self.menu.options.scroll_at(
                        &self.settings,
                        (batch.width, batch.height),
                        self.menu.cursor,
                        amount,
                    );
                } else if self.menu.profiles_open && self.menu.launcher_page == LauncherPage::Mods {
                    if let Some(id) = self.menu.pending_mod_toggle.as_deref() {
                        if let Some(item) = self
                            .menu
                            .local_mods
                            .iter()
                            .find(|item| item.id.as_deref() == Some(id))
                        {
                            let content_width = (batch.width - 40.0).clamp(280.0, 560.0);
                            let lines = local_mod_detail_lines(
                                item,
                                &self.gui.as_ref().unwrap().atlas,
                                content_width - 24.0,
                            );
                            let visible = launcher_mod_detail_visible_lines(batch.height);
                            let max_scroll = lines.len().saturating_sub(visible.max(1));
                            if amount > 0.0 {
                                self.menu.mod_details_scroll = self
                                    .menu
                                    .mod_details_scroll
                                    .saturating_sub(amount.ceil() as usize);
                            } else if amount < 0.0 {
                                self.menu.mod_details_scroll = self
                                    .menu
                                    .mod_details_scroll
                                    .saturating_add((-amount).ceil() as usize)
                                    .min(max_scroll);
                            }
                        }
                    } else {
                        let visible = launcher_mod_visible_rows(batch.height);
                        let max_scroll = self.menu.local_mods.len().saturating_sub(visible.max(1));
                        if amount > 0.0 {
                            self.menu.local_mod_scroll = self
                                .menu
                                .local_mod_scroll
                                .saturating_sub(amount.ceil() as usize);
                        } else if amount < 0.0 {
                            self.menu.local_mod_scroll = self
                                .menu
                                .local_mod_scroll
                                .saturating_add((-amount).ceil() as usize)
                                .min(max_scroll);
                        }
                    }
                } else if self.menu.profiles_open && self.menu.launcher_page == LauncherPage::Builds
                {
                    let has_status =
                        self.menu.profile_error.is_some() && self.menu.profile_name_edit.is_none();
                    let visible = launcher_profile_visible_rows(batch.height, has_status);
                    let max_scroll = launcher_profile_max_scroll(self.menu.profiles.len(), visible);
                    if amount > 0.0 {
                        self.menu.profile_scroll = self
                            .menu
                            .profile_scroll
                            .saturating_sub(amount.ceil() as usize);
                    } else if amount < 0.0 {
                        self.menu.profile_scroll = self
                            .menu
                            .profile_scroll
                            .saturating_add((-amount).ceil() as usize)
                            .min(max_scroll);
                    }
                } else if let Some(title) = &mut self.menu.title {
                    title.scroll_worlds(amount, self.menu.cursor, (batch.width, batch.height));
                }
            }
            WindowEvent::Ime(winit::event::Ime::Commit(text))
                if self.menu.profiles_open && self.menu.profile_name_edit.is_some() =>
            {
                if let Some(name) = &mut self.menu.profile_name_edit {
                    let limit = launcher_profile_name_character_limit(self.menu.profile_name_mode);
                    for character in text.chars().filter(|c| !c.is_control()) {
                        if name.chars().count() < limit {
                            name.push(character);
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if self.menu.pending_delete_profile.is_some()
                    && event.physical_key == PhysicalKey::Code(KeyCode::Escape)
                {
                    self.menu.pending_delete_profile = None;
                } else if self.menu.pending_mod_delete.is_some()
                    && event.physical_key == PhysicalKey::Code(KeyCode::Escape)
                {
                    self.menu.pending_mod_delete = None;
                    self.menu.profile_error = None;
                } else if self.menu.pending_mod_toggle.is_some()
                    && event.physical_key == PhysicalKey::Code(KeyCode::Escape)
                {
                    self.menu.pending_mod_toggle = None;
                    self.menu.mod_details_scroll = 0;
                } else if self.menu.profiles_open && self.menu.profile_name_edit.is_some() {
                    self.profile_name_key(&event);
                } else if !self.menu.options_open
                    && self.menu.win.is_none()
                    && self.menu.pending.is_none()
                    && event.physical_key == PhysicalKey::Code(KeyCode::KeyP)
                {
                    self.menu.profiles_open = true;
                    self.menu.launcher_page = LauncherPage::Builds;
                } else if !self.menu.options_open
                    && self.menu.win.is_none()
                    && self.menu.pending.is_none()
                    && event.physical_key == PhysicalKey::Code(KeyCode::KeyH)
                {
                    self.menu.profiles_open = true;
                    self.menu.launcher_page = LauncherPage::Home;
                } else if event.physical_key == PhysicalKey::Code(KeyCode::F11) {
                    self.settings.fullscreen = !self.settings.fullscreen;
                    self.apply_menu_settings();
                    self.save_menu_settings();
                } else if self.menu.options_open {
                    let shortcut = self.menu.shortcut(&event);
                    let atlas = &self.gui.as_ref().unwrap().atlas;
                    let handled = shortcut.is_some_and(|s| {
                        self.menu
                            .options
                            .shortcut(atlas, s, &mut self.menu.clipboard)
                    });
                    if !handled && let PhysicalKey::Code(key) = event.physical_key {
                        let events = self.menu.options.key(
                            &mut self.settings,
                            atlas,
                            key,
                            event.text.as_deref(),
                        );
                        self.menu_option_events(events);
                    }
                } else {
                    self.menu.title_key(&event);
                    self.save_menu_address();
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn draw_menu(&mut self, batch: &mut HudBatch) {
        self.menu.poll_resource_install();
        if self.menu.local_mods_profile != self.menu.selected_profile {
            self.menu.refresh_local_mods(&self.settings);
        }
        #[cfg(target_os = "ios")]
        {
            self.poll_launcher_account();
            self.poll_document_picker();
        }
        let Some(gui) = &self.gui else { return };
        if self.menu.options_open {
            self.menu
                .options
                .draw(&self.settings, batch, &gui.atlas, self.menu.cursor);
        } else if self.menu.profiles_open && self.menu.pending.is_none() {
            // Paint the entire canvas first, then draw interactive launcher
            // content inside UIKit's safe area. The renderer keeps its original
            // full-window projection; only the launcher viewport is inset.
            let full_width = batch.width;
            let full_height = batch.height;
            let [safe_top, safe_left, safe_bottom, safe_right] = self.launcher_safe_insets(batch);
            launcher_draw_background(batch, &gui.atlas, full_width, full_height, safe_top);
            let start = batch.vertices.len();
            batch.width = (full_width - safe_left - safe_right).max(1.0);
            batch.height = (full_height - safe_top - safe_bottom).max(1.0);
            match self.menu.launcher_page {
                LauncherPage::Home => self.draw_launcher_home(batch, &gui.atlas),
                LauncherPage::Builds => self.draw_profile_manager(batch, &gui.atlas),
                page => self.draw_launcher_info(batch, &gui.atlas, page),
            }
            if !self.game_loading_started
                && self.menu.profile_name_edit.is_none()
                && self.menu.pending_delete_profile.is_none()
            {
                self.draw_launcher_navigation(batch, &gui.atlas);
            }
            batch.translate_since(start, safe_left, safe_top);
            batch.width = full_width;
            batch.height = full_height;
        } else if self.menu.pending.is_some() {
            horizon_client::level_loading::draw_progress(
                batch,
                &gui.atlas,
                self.progress.line(),
                self.progress.fraction(),
            );
        } else if let Some((win, frame)) = &mut self.menu.win {
            let now = Instant::now();
            // 20 ticks a second: the startup menu runs no tick rate.
            let delta_ticks = now.duration_since(*frame).as_secs_f32() * 20.0;
            *frame = now;
            win.draw(batch, &gui.atlas, delta_ticks, Default::default());
            if win.finished(batch.height) {
                self.menu.win = None;
            }
        } else if self.menu.options_open {
            self.menu
                .options
                .draw(&self.settings, batch, &gui.atlas, self.menu.cursor);
        } else if let Some(title) = &mut self.menu.title {
            title.poll_backup();
            let _ = title.update_toast(self.settings.notification_display_time);
            title.draw(
                &gui.atlas,
                batch,
                self.menu.cursor,
                self.settings.file.bool("hideSplashTexts"),
            );
        }

        // Show the exact build identity in a high-contrast Blocks badge.
        let build_version =
            option_env!("HORIZON_BUILD_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
        let build_label = format!("HORIZON {build_version}");
        let label_width = HudBatch::text_width(&gui.atlas, &build_label);
        let badge_width = label_width + 16.0;
        let badge_height = 22.0;
        let badge_x = (batch.width - badge_width - 8.0).max(4.0);
        let badge_y = (batch.height - badge_height - 4.0).max(4.0);
        batch.fill(
            &gui.atlas,
            badge_x,
            badge_y,
            badge_width,
            badge_height,
            horizon_client::hud::rgba(8, 7, 14, 255),
        );
        batch.fill(
            &gui.atlas,
            badge_x + 2.0,
            badge_y + 2.0,
            (badge_width - 4.0).max(0.0),
            badge_height - 4.0,
            horizon_client::hud::rgba(30, 24, 48, 255),
        );
        batch.fill(
            &gui.atlas,
            badge_x + 2.0,
            badge_y + 2.0,
            (badge_width - 4.0).max(0.0),
            2.0,
            horizon_client::hud::rgba(139, 105, 255, 255),
        );
        batch.text(
            &gui.atlas,
            &build_label,
            badge_x + 8.0,
            badge_y + 16.0,
            horizon_client::hud::rgba(205, 190, 255, 255),
            false,
        );
    }

    #[cfg(target_os = "ios")]
    fn poll_document_picker(&mut self) {
        let Some(result) = horizon_ios::take_document_picker_result() else {
            return;
        };
        match result {
            horizon_ios::DocumentPickerResult::Selected(source) => {
                let Some(dir) = self.menu.pending_mod_import_dir.take() else {
                    return;
                };
                match horizon_client::mod_list::import_local(&source, &dir) {
                    Ok(file_name) => {
                        self.menu.local_mods_profile = None;
                        self.menu.profile_error =
                            Some(format!("Мод {file_name} импортирован в выбранную сборку."));
                    }
                    Err(error) => {
                        self.menu.profile_error =
                            Some(format!("Не удалось импортировать мод: {error}"));
                    }
                }
            }
            horizon_ios::DocumentPickerResult::Cancelled => {
                self.menu.pending_mod_import_dir = None;
            }
            horizon_ios::DocumentPickerResult::Failed(error) => {
                self.menu.pending_mod_import_dir = None;
                self.menu.profile_error =
                    Some(format!("Не удалось открыть выбранный файл: {error}"));
            }
        }
    }

    #[cfg(target_os = "ios")]
    fn poll_launcher_account(&mut self) {
        let state = self
            .menu
            .account_sign_in
            .as_ref()
            .map(horizon_account::SignIn::state);
        let Some(horizon_account::SignInState::Done(result)) = state else {
            return;
        };
        self.menu.account_sign_in = None;
        match result {
            Ok(saved) => {
                let uuid =
                    horizon_client::auth::parse_uuid(&saved.account.uuid).unwrap_or_default();
                let mut session = horizon_client::auth::AuthSession::new(
                    &saved.account.name,
                    uuid,
                    saved.secrets.minecraft_token(),
                );
                session.xuid = saved.secrets.xuid().map(str::to_owned);
                horizon_client::auth::set_current(session);
                let path = horizon_client::logging::data_dir()
                    .join("horizon")
                    .join("account.json");
                self.menu.account_error = saved.save(&path).err();
            }
            Err(error) => self.menu.account_error = Some(error),
        }
    }

    fn profile_name_key(&mut self, event: &KeyEvent) {
        match event.physical_key {
            PhysicalKey::Code(KeyCode::Escape) => self.cancel_profile_name_edit(),
            PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) => {
                self.save_profile_name_edit();
            }
            PhysicalKey::Code(KeyCode::Backspace) => {
                if let Some(name) = &mut self.menu.profile_name_edit {
                    name.pop();
                }
            }
            _ => {
                if let (Some(name), Some(text)) = (&mut self.menu.profile_name_edit, &event.text) {
                    let limit = launcher_profile_name_character_limit(self.menu.profile_name_mode);
                    for character in text.chars().filter(|c| !c.is_control()) {
                        if name.chars().count() < limit {
                            name.push(character);
                        }
                    }
                }
            }
        }
    }

    fn cancel_profile_name_edit(&mut self) {
        self.menu.profile_name_edit = None;
        self.menu.profile_error = None;
        if let Some(window) = &self.window {
            window.set_ime_allowed(false);
        }
    }

    /// Save/cancel controls for the profile-name dialog. Tapping the input
    /// reopens the iOS keyboard; tapping outside only dismisses the keyboard.
    fn profile_name_dialog_click(&mut self) {
        let batch = self.launcher_layout_batch();
        let width = batch.width;
        let height = batch.height;
        let content_width = (width - 40.0_f32).clamp(280.0, 560.0);
        let (dialog_x, dialog_y, dialog_width, _, button_y, button_width) =
            launcher_profile_name_dialog_layout(width, height, content_width);
        let first_x = dialog_x + 12.0;
        let second_x = first_x + button_width + 8.0;
        let x = self.menu.cursor.0;
        let y = self.menu.cursor.1;

        if (button_y..=button_y + 32.0).contains(&y) {
            if (first_x..=first_x + button_width).contains(&x) {
                self.cancel_profile_name_edit();
                return;
            }
            if (second_x..=second_x + button_width).contains(&x) {
                self.save_profile_name_edit();
                return;
            }
        }

        let input_y = dialog_y + 34.0;
        if (dialog_x + 12.0..=dialog_x + dialog_width - 12.0).contains(&x)
            && (input_y..=input_y + 30.0).contains(&y)
        {
            if let Some(window) = &self.window {
                window.set_ime_allowed(true);
            }
        } else if let Some(window) = &self.window {
            window.set_ime_allowed(false);
        }
    }

    fn save_profile_name_edit(&mut self) {
        let Some(name) = self.menu.profile_name_edit.take() else {
            return;
        };
        if self.menu.profile_name_mode == ProfileNameMode::OfflineName {
            let name = name.trim().to_owned();
            if !horizon_client::offline_name::is_valid(&name) {
                self.menu.profile_name_edit = Some(name);
                self.menu.profile_error = Some(
                    "Ник должен содержать 1–16 символов: латинские буквы, цифры или _.".into(),
                );
                return;
            }
            let Some(path) = self
                .menu
                .selected_game_path(horizon_client::offline_name::FILE)
            else {
                self.menu.profile_name_edit = Some(name);
                self.menu.profile_error = Some("Сначала выберите сборку.".into());
                return;
            };
            match std::fs::write(path, format!("name:{name}\n")) {
                Ok(()) => {
                    self.menu.profile_error = None;
                    self.cancel_profile_name_edit();
                }
                Err(error) => {
                    self.menu.profile_name_edit = Some(name);
                    self.menu.profile_error = Some(format!("Не удалось сохранить ник: {error}"));
                }
            }
            return;
        }

        let result = if let Some(store) = &self.menu.profile_store {
            match self.menu.profile_name_mode {
                ProfileNameMode::Rename => self
                    .menu
                    .selected_profile
                    .as_deref()
                    .ok_or_else(|| "Сначала выберите сборку.".to_owned())
                    .and_then(|id| store.rename(id, &name)),
                ProfileNameMode::Create => store.create(&name, "26.3"),
                ProfileNameMode::Duplicate => self
                    .menu
                    .selected_profile
                    .as_deref()
                    .ok_or_else(|| "Сначала выберите сборку.".to_owned())
                    .and_then(|id| store.duplicate(id, &name)),
                ProfileNameMode::OfflineName => Err("Неверный режим редактирования ника.".into()),
            }
        } else {
            Err("Хранилище сборок недоступно.".to_owned())
        };
        match result {
            Ok(profile) => {
                if let Some(store) = &self.menu.profile_store {
                    // Re-read the canonical store after every mutation. This keeps
                    // the visible list, ordering and selected profile in sync with
                    // persisted state rather than relying on a local push/update.
                    match store.list() {
                        Ok(profiles) => self.menu.profiles = profiles,
                        Err(error) => {
                            self.menu.profile_error =
                                Some(format!("Сборка сохранена, но список не обновлён: {error}"));
                        }
                    }
                    match store.select(&profile.id) {
                        Ok(()) => {
                            self.menu.selected_profile = Some(profile.id.clone());
                            self.settings = store
                                .options_path(&profile.id)
                                .map(|path| Settings::load(&path))
                                .unwrap_or_default();
                            self.menu.reload_packs = true;
                            if self.menu.profile_error.is_none() {
                                self.menu.profile_error = None;
                            }
                            self.apply_menu_settings();
                        }
                        Err(error) => self.menu.profile_error = Some(error),
                    }
                    self.menu.profile_scroll = launcher_profile_scroll_limit(
                        self.menu.profiles.len(),
                        launcher_profile_visible_rows(self.menu_size()[1] as f32, false),
                        self.menu.profile_scroll,
                    );
                }
            }
            Err(error) => {
                self.menu.profile_name_edit = Some(name);
                self.menu.profile_error = Some(error);
            }
        }
        if self.menu.profile_name_edit.is_none() {
            if let Some(window) = &self.window {
                window.set_ime_allowed(false);
            }
        }
    }

    fn profile_manager_click(&mut self) {
        let batch = self.launcher_layout_batch();
        let width = batch.width;
        let height = batch.height;
        // The batch and pointer coordinates are already expressed relative to
        // the safe viewport; do not subtract UIKit insets a second time.
        let content_height = height;
        let content_width = (width - 40.0).clamp(280.0, 560.0);
        let left = (width - content_width) / 2.0;
        if self.menu.pending_delete_profile.is_none()
            && self.menu.pending_mod_delete.is_none()
            && self.menu.profile_name_edit.is_none()
        {
            if !self.menu.launcher_sidebar_open
                && let Some(index) =
                    launcher_bottom_nav_index(self.menu.cursor.0, self.menu.cursor.1, width, height)
            {
                let next_page = launcher_page_from_navigation_index(index);
                if next_page == LauncherPage::Mods && self.menu.launcher_page != next_page {
                    self.menu.local_mods_profile = None;
                }
                self.menu.launcher_page = next_page;
                return;
            }

            let menu_button_x = width - 52.0;
            if self.menu.cursor.0 >= menu_button_x
                && self.menu.cursor.0 <= width
                && self.menu.cursor.1 >= 8.0
                && self.menu.cursor.1 <= 50.0
            {
                self.menu.launcher_sidebar_open = !self.menu.launcher_sidebar_open;
                return;
            }
            if self.menu.launcher_sidebar_open {
                let drawer_width = (width * 0.72).clamp(220.0, 280.0).min(width - 48.0);
                let drawer_left = 0.0;
                let nav_height = content_height.max(240.0);
                let (nav_top, row_height, row_gap) = launcher_sidebar_layout(nav_height);
                let row_step = row_height + row_gap;
                let x = self.menu.cursor.0;
                let y = self.menu.cursor.1;
                let in_drawer = x >= drawer_left && x <= drawer_left + drawer_width;
                let footer_top = height - 92.0;
                if in_drawer && content_height >= 440.0 && y >= footer_top && y <= height {
                    self.menu.launcher_page = LauncherPage::Account;
                } else if in_drawer && (nav_top..nav_top + 5.0 * row_step - row_gap).contains(&y) {
                    let index = ((y - nav_top) / row_step).floor() as usize;
                    let row_y = nav_top + index as f32 * row_step;
                    if y <= row_y + row_height {
                        let next_page = launcher_page_from_navigation_index(index);
                        if next_page == LauncherPage::Mods && self.menu.launcher_page != next_page {
                            self.menu.local_mods_profile = None;
                        }
                        self.menu.launcher_page = next_page;
                    }
                }
                self.menu.launcher_sidebar_open = false;
                return;
            }
        }
        if let Some(id) = self.menu.pending_delete_profile.clone() {
            let dialog_width = (content_width - 24.0).max(260.0);
            let dialog_x = (width - dialog_width) / 2.0;
            let dialog_y = (height - 164.0) / 2.0;
            let button_y = dialog_y + 116.0;
            let button_width = (dialog_width - 42.0) / 2.0;
            let delete_x = dialog_x + 28.0 + button_width;
            if (button_y..=button_y + 36.0).contains(&self.menu.cursor.1) {
                if (dialog_x + 14.0..dialog_x + 14.0 + button_width).contains(&self.menu.cursor.0) {
                    self.menu.pending_delete_profile = None;
                } else if (delete_x..=delete_x + button_width).contains(&self.menu.cursor.0) {
                    self.menu.pending_delete_profile = None;
                    let Some(store) = self.menu.profile_store.clone() else {
                        self.menu.profile_error = Some("Хранилище сборок недоступно.".into());
                        return;
                    };
                    let result = store.delete(&id);
                    let refresh_error = match store.list() {
                        Ok(profiles) => {
                            self.menu.profiles = profiles;
                            None
                        }
                        Err(error) => Some(format!("Не удалось обновить список сборок: {error}")),
                    };
                    self.menu.selected_profile = store.selected_id().ok().flatten();
                    self.menu.profile_scroll = self
                        .menu
                        .profile_scroll
                        .min(self.menu.profiles.len().saturating_sub(1));
                    if let Some(selected) = self.menu.selected_profile.as_deref() {
                        self.settings = store
                            .options_path(selected)
                            .map(|path| Settings::load(&path))
                            .unwrap_or_default();
                    } else {
                        self.settings = Settings::default();
                    }
                    self.menu.reload_packs = true;
                    self.apply_menu_settings();
                    self.menu.profile_error = match result {
                        Ok(_) => refresh_error,
                        Err(error) => Some(error),
                    };
                } else {
                    self.menu.pending_delete_profile = None;
                }
            } else if self.menu.cursor.0 < dialog_x
                || self.menu.cursor.0 > dialog_x + dialog_width
                || self.menu.cursor.1 < dialog_y
                || self.menu.cursor.1 > dialog_y + 164.0
            {
                self.menu.pending_delete_profile = None;
            }
            return;
        }
        if let Some(id) = self.menu.pending_mod_toggle.clone() {
            let button_y = launcher_mod_detail_button_y(height);
            if (button_y..=button_y + 42.0).contains(&self.menu.cursor.1) {
                let button_gap = 8.0;
                let button_width = (content_width - 2.0 * button_gap) / 3.0;
                let toggle_range = left..=left + button_width;
                let delete_left = left + button_width + button_gap;
                let delete_range = delete_left..=delete_left + button_width;
                let back_left = left + 2.0 * (button_width + button_gap);
                let back_range = back_left..=left + content_width;

                if toggle_range.contains(&self.menu.cursor.0) {
                    let previous = self
                        .menu
                        .local_mods
                        .iter()
                        .find(|item| item.id.as_deref() == Some(id.as_str()))
                        .cloned();
                    let fresh = self
                        .menu
                        .profile_store
                        .as_ref()
                        .and_then(|store| {
                            self.menu
                                .selected_profile
                                .as_deref()
                                .and_then(|profile| store.mods_dir(profile).ok())
                        })
                        .map(|dir| {
                            horizon_client::mod_list::discover_local(&dir, &self.settings.mods)
                        })
                        .unwrap_or_default();
                    let current = fresh
                        .iter()
                        .find(|item| item.id.as_deref() == Some(id.as_str()))
                        .cloned();
                    if previous == current
                        && current.as_ref().is_some_and(|item| item.problem.is_none())
                    {
                        if !self.settings.mods.enabled.remove(&id) {
                            self.settings.mods.enabled.insert(id);
                        }
                        if let Ok(game_dir) = self.menu.selected_game_dir() {
                            self.settings.save(&game_dir.join("options.txt"));
                        }
                        self.menu.refresh_local_mods(&self.settings);
                        self.menu.profile_error = None;
                    } else {
                        self.menu.local_mods = fresh;
                        self.menu.pending_mod_toggle = self
                            .menu
                            .local_mods
                            .iter()
                            .find(|item| {
                                item.id.as_deref() == Some(id.as_str()) && item.problem.is_none()
                            })
                            .and_then(|item| item.id.clone());
                        self.menu.pending_mod_delete = None;
                        self.menu.mod_details_scroll = 0;
                        self.menu.profile_error = Some(
                            "Пакет изменился после проверки. Проверьте обновлённые сведения."
                                .into(),
                        );
                    }
                } else if delete_range.contains(&self.menu.cursor.0) {
                    if self.menu.pending_mod_delete.as_deref() == Some(id.as_str()) {
                        let file_name = self
                            .menu
                            .local_mods
                            .iter()
                            .find(|item| item.id.as_deref() == Some(id.as_str()))
                            .map(|item| item.file_name.clone());
                        let result = self
                            .menu
                            .profile_store
                            .as_ref()
                            .and_then(|store| {
                                self.menu
                                    .selected_profile
                                    .as_deref()
                                    .and_then(|profile| store.mods_dir(profile).ok())
                            })
                            .zip(file_name)
                            .map(|(dir, file_name)| {
                                horizon_client::mod_list::remove_local(&dir, &file_name, &id)
                            });
                        match result {
                            Some(Ok(())) => {
                                self.settings.mods.enabled.remove(&id);
                                self.settings.mods.disabled.remove(&id);
                                self.settings.mods.keys.remove(&id);
                                if let Ok(game_dir) = self.menu.selected_game_dir() {
                                    self.settings.save(&game_dir.join("options.txt"));
                                }
                                self.menu.refresh_local_mods(&self.settings);
                                self.menu.profile_error = Some("Мод удалён из этой сборки.".into());
                            }
                            Some(Err(error)) => self.menu.profile_error = Some(error),
                            None => {
                                self.menu.profile_error =
                                    Some("Не удалось определить файл выбранного мода.".into());
                            }
                        }
                    } else {
                        self.menu.pending_mod_delete = Some(id.clone());
                        self.menu.profile_error =
                            Some("Нажмите «УДАЛИТЬ?» ещё раз для подтверждения.".into());
                    }
                } else if back_range.contains(&self.menu.cursor.0) {
                    self.menu.pending_mod_toggle = None;
                    self.menu.pending_mod_delete = None;
                    self.menu.mod_details_scroll = 0;
                    self.menu.profile_error = None;
                }
            }
            return;
        }
        if self.menu.launcher_page == LauncherPage::Mods {
            let folder_button_y = launcher_mod_folder_button_y(height);
            if self.menu.cursor.1 >= folder_button_y
                && self.menu.cursor.1 <= folder_button_y + 26.0
                && self.menu.cursor.0 >= left
                && self.menu.cursor.0 <= left + content_width
            {
                let import_button = {
                    #[cfg(target_os = "ios")]
                    {
                        self.menu.cursor.0 < left + content_width / 2.0
                    }
                    #[cfg(not(target_os = "ios"))]
                    {
                        false
                    }
                };
                if let (Some(store), Some(profile)) = (
                    self.menu.profile_store.as_ref(),
                    self.menu.selected_profile.as_deref(),
                ) {
                    match store.mods_dir(profile) {
                        Ok(dir) => match std::fs::create_dir_all(&dir) {
                            Ok(()) => {
                                if import_button {
                                    #[cfg(target_os = "ios")]
                                    {
                                        let view_controller = self
                                            .window
                                            .as_ref()
                                            .and_then(|window| super::ui_view_controller(window));
                                        if horizon_ios::pick_hmod(view_controller) {
                                            self.menu.pending_mod_import_dir = Some(dir);
                                            self.menu.profile_error = Some(
                                                "Выберите файл .hmod в приложении «Файлы».".into(),
                                            );
                                        } else {
                                            self.menu.profile_error = Some(
                                                "Не удалось открыть системный выбор файлов.".into(),
                                            );
                                        }
                                    }
                                } else {
                                    packs::open_folder(&dir);
                                    // Rescan when the player returns from Files.
                                    self.menu.local_mods_profile = None;
                                    self.menu.profile_error = None;
                                }
                            }
                            Err(error) => {
                                self.menu.profile_error =
                                    Some(format!("Не удалось открыть папку модов: {error}"));
                            }
                        },
                        Err(error) => self.menu.profile_error = Some(error),
                    }
                }
                return;
            }
            let list_top = launcher_mod_list_top(height);
            let row_height = launcher_mod_row_height(height);
            let row_gap = 8.0;
            let visible = launcher_mod_visible_rows(height);
            let row = ((self.menu.cursor.1 - list_top) / (row_height + row_gap)).floor() as usize;
            let max_scroll = self.menu.local_mods.len().saturating_sub(visible.max(1));
            let index = self.menu.local_mod_scroll.min(max_scroll) + row;
            if self.menu.cursor.1 >= list_top
                && self.menu.cursor.0 >= left
                && self.menu.cursor.0 <= left + content_width
                && row < visible.max(1)
                && index < self.menu.local_mods.len()
                && self.menu.cursor.1 < list_top + row as f32 * (row_height + row_gap) + row_height
            {
                let (mod_id, problem) = {
                    let item = &self.menu.local_mods[index];
                    (
                        item.id.clone().filter(|_| item.problem.is_none()),
                        item.problem.clone(),
                    )
                };
                if let Some(id) = mod_id {
                    self.menu.pending_mod_toggle = Some(id);
                    self.menu.pending_mod_delete = None;
                    self.menu.mod_details_scroll = 0;
                    self.menu.profile_error = None;
                } else if let Some(problem) = problem {
                    self.menu.profile_error = Some(problem);
                }
                return;
            }
        }
        let create_x = left + content_width - 104.0;
        if self.menu.launcher_page == LauncherPage::Builds
            && (58.0..=100.0).contains(&self.menu.cursor.1)
            && (create_x..=create_x + 104.0).contains(&self.menu.cursor.0)
        {
            self.menu.profile_name_mode = ProfileNameMode::Create;
            self.menu.profile_name_edit = Some(format!("Сборка {}", self.menu.profiles.len() + 1));
            self.menu.profile_error = None;
            if let Some(window) = &self.window {
                window.set_ime_allowed(true);
            }
            return;
        }
        if self.menu.launcher_page == LauncherPage::Builds {
            let has_status =
                self.menu.profile_error.is_some() && self.menu.profile_name_edit.is_none();
            let visible = launcher_profile_visible_rows(height, has_status);
            let scroll = launcher_profile_scroll_limit(
                self.menu.profiles.len(),
                visible,
                self.menu.profile_scroll,
            );
            let index = launcher_profile_row_index(
                self.menu.cursor.1,
                height,
                scroll,
                visible.max(1),
                self.menu.profiles.len(),
            );
            if self.menu.cursor.0 >= left
                && self.menu.cursor.0 <= left + content_width
                && let Some(index) = index
            {
                let id = self.menu.profiles[index].id.clone();
                if let Some(store) = &self.menu.profile_store {
                    match store.select(&id) {
                        Ok(()) => {
                            self.menu.selected_profile = Some(id.clone());
                            self.settings = match self
                                .menu
                                .profile_store
                                .as_ref()
                                .and_then(|store| store.options_path(&id).ok())
                            {
                                Some(path) => Settings::load(&path),
                                None => Settings::default(),
                            };
                            self.menu.reload_packs = true;
                            self.menu.profile_error = None;
                            self.apply_menu_settings();
                        }
                        Err(error) => self.menu.profile_error = Some(error),
                    }
                }
                return;
            }
        }
        if self.menu.launcher_page == LauncherPage::Account {
            let content_width: f32 = (width - 40.0).clamp(280.0, 560.0);
            let left = (width - content_width) / 2.0;
            let (_, _, _, account_button_y) = launcher_account_layout(height);
            if self.menu.cursor.0 < left || self.menu.cursor.0 > left + content_width {
                return;
            }
            let (_, _, offline_button_y, offline_button_height) =
                launcher_offline_account_layout(height);
            if (offline_button_y..=offline_button_y + offline_button_height)
                .contains(&self.menu.cursor.1)
            {
                let current = self
                    .menu
                    .selected_game_path(horizon_client::offline_name::FILE)
                    .and_then(|path| std::fs::read_to_string(path).ok())
                    .and_then(|text| {
                        text.lines()
                            .find_map(|line| line.strip_prefix("name:").map(str::to_owned))
                    })
                    .filter(|name| horizon_client::offline_name::is_valid(name))
                    .unwrap_or_else(|| {
                        horizon_client::offline_name::load_or_create(
                            &self.menu.selected_game_dir().unwrap_or_default(),
                        )
                    });
                self.menu.profile_name_mode = ProfileNameMode::OfflineName;
                self.menu.profile_name_edit = Some(current);
                self.menu.profile_error = None;
                if let Some(window) = &self.window {
                    window.set_ime_allowed(true);
                }
            } else if (account_button_y..=account_button_y + 42.0).contains(&self.menu.cursor.1) {
                if horizon_client::auth::current().is_some() {
                    horizon_client::auth::clear_current();
                    #[cfg(target_os = "ios")]
                    {
                        let path = horizon_client::logging::data_dir()
                            .join("horizon")
                            .join("account.json");
                        horizon_account::Saved::forget(&path);
                    }
                } else {
                    #[cfg(target_os = "ios")]
                    {
                        match self
                            .menu
                            .account_sign_in
                            .as_ref()
                            .map(horizon_account::SignIn::state)
                        {
                            Some(horizon_account::SignInState::Code(code)) => {
                                horizon_ios::open_url(&format!(
                                    "{}?otc={}",
                                    code.verification_uri, code.user_code
                                ));
                            }
                            Some(_) => {
                                if let Some(sign_in) = self.menu.account_sign_in.take() {
                                    sign_in.cancel();
                                }
                            }
                            None => {
                                self.menu.account_error = None;
                                self.menu.account_sign_in = Some(horizon_account::SignIn::start());
                            }
                        }
                    }
                }
            }
            return;
        }
        if self.menu.launcher_page != LauncherPage::Builds {
            let content_width = (width - 40.0).clamp(280.0, 560.0);
            let left = (width - content_width) / 2.0;
            let (play_y, play_height, builds_y) = launcher_home_button_layout(height);
            if self.menu.launcher_page == LauncherPage::Home {
                if let Some((account_x, account_width)) =
                    launcher_home_account_chip_layout(width, left, content_width)
                {
                    if (account_x..=account_x + account_width).contains(&self.menu.cursor.0)
                        && (38.0..=80.0).contains(&self.menu.cursor.1)
                    {
                        self.menu.launcher_page = LauncherPage::Account;
                        return;
                    }
                }
                if self.menu.cursor.1 >= play_y
                    && self.menu.cursor.1 <= play_y + play_height
                    && self.menu.selected_profile.is_some()
                {
                    if self.menu.resource_install.is_some() || self.menu.resource_restart_required {
                        self.menu.resource_install_status =
                            Some(if self.menu.resource_restart_required {
                                "Перезапустите приложение.".into()
                            } else {
                                "Дождитесь завершения установки ресурсов.".into()
                            });
                    } else if self.game_loading_started {
                        self.menu.resource_install_status =
                            Some("Подождите, игровые ресурсы загружаются.".into());
                    } else {
                        self.menu.profile_error = None;
                        #[cfg(target_os = "ios")]
                        if let Err(error) = self.start_game_resources() {
                            self.menu.resource_install_status =
                                Some(format!("Не удалось начать загрузку ресурсов: {error}"));
                        }
                        #[cfg(not(target_os = "ios"))]
                        {
                            self.menu.profiles_open = false;
                        }
                    }
                } else if self.menu.cursor.1 >= builds_y
                    && self.menu.cursor.1 <= builds_y + launcher_home_builds_height(height)
                {
                    self.menu.launcher_page = LauncherPage::Builds;
                }
            } else if self.menu.launcher_page == LauncherPage::Settings
                && self.menu.cursor.0 >= left
                && self.menu.cursor.0 <= left + content_width
            {
                let (game_card_y, game_button_y, _, resources_button_y, _) =
                    launcher_settings_layout(height);
                if height >= 500.0 {
                    let category_top = game_card_y + 48.0;
                    if let Some(index) = launcher_settings_category_index(
                        self.menu.cursor.0,
                        self.menu.cursor.1,
                        left,
                        content_width,
                        category_top,
                    ) {
                        let page = match index {
                            0 => Page::Graphics,
                            1 => Page::Sound,
                            2 => Page::Controls,
                            3 => Page::Touch,
                            4 => Page::Chat,
                            5 => Page::Accessibility,
                            6 => Page::Controller,
                            7 => Page::Language,
                            8 => Page::Packs,
                            _ => Page::ShaderPacks,
                        };
                        self.menu.options.open_at(false, page);
                        self.menu.options_open = true;
                        return;
                    }
                    if (game_button_y..=game_button_y + 28.0).contains(&self.menu.cursor.1) {
                        self.menu.options.open_at(false, Page::Main);
                        self.menu.options_open = true;
                    } else if (resources_button_y..=resources_button_y + 30.0)
                        .contains(&self.menu.cursor.1)
                    {
                        self.menu.start_resource_install();
                    }
                } else if (game_button_y..=game_button_y + 30.0).contains(&self.menu.cursor.1) {
                    self.menu.options.open_at(false, Page::Main);
                    self.menu.options_open = true;
                } else if (resources_button_y..=resources_button_y + 30.0)
                    .contains(&self.menu.cursor.1)
                {
                    self.menu.start_resource_install();
                }
            }
            return;
        }
        let actions_y = launcher_build_actions_y(height);
        if self.menu.launcher_page == LauncherPage::Builds
            && self.menu.cursor.1 >= actions_y
            && self.menu.cursor.1 <= actions_y + 52.0
            && self.menu.cursor.0 >= left
            && self.menu.cursor.0 <= left + content_width
        {
            let Some(action) = launcher_build_action_index(self.menu.cursor.0, left, content_width)
            else {
                return;
            };
            let selected_id = self.menu.selected_profile.clone();
            if selected_id.is_none() {
                self.menu.profile_error = Some("Сначала выберите сборку.".into());
                return;
            }
            if action == 0 {
                if self.menu.selected_profile.is_some() {
                    self.menu.profile_name_mode = ProfileNameMode::Duplicate;
                    self.menu.profile_name_edit =
                        Some(format!("Копия {}", self.menu.profiles.len() + 1));
                    self.menu.profile_error = None;
                    if let Some(window) = &self.window {
                        window.set_ime_allowed(true);
                    }
                }
            } else if action == 1 {
                if let Some(id) = selected_id {
                    if let Some(profile) = self.menu.profiles.iter().find(|p| p.id == id) {
                        self.menu.profile_name_mode = ProfileNameMode::Rename;
                        self.menu.profile_name_edit = Some(profile.name.clone());
                        self.menu.profile_error = None;
                        if let Some(window) = &self.window {
                            window.set_ime_allowed(true);
                        }
                    }
                }
            } else if action == 2 {
                if let Some(id) = selected_id {
                    self.menu.pending_delete_profile = Some(id);
                    self.menu.profile_error = None;
                }
            } else if action == 3 {
                self.menu.options.open_at(false, Page::Main);
                self.menu.options_open = true;
                self.menu.profile_error = None;
            } else if self.menu.selected_profile.is_some() {
                // Activate only after the resource worker has finished. Changing
                // the process CWD while it is loading could redirect its paths.
                self.menu.profiles_open = false;
                self.menu.profile_name_edit = None;
                if let Some(window) = &self.window {
                    window.set_ime_allowed(false);
                }
                self.menu.profile_error = None;
            }
        }
    }

    fn launcher_draw_navigation_icon(
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        index: usize,
        x: f32,
        y: f32,
        color: u32,
    ) {
        const ICONS: [[&str; 8]; 5] = [
            [
                "00011000", "00111100", "01111110", "11011011", "11011011", "11000011", "11000011",
                "11111111",
            ],
            [
                "11111111", "10000001", "10100101", "10100101", "10000001", "11111111", "00111100",
                "00100100",
            ],
            [
                "00111100", "01000010", "10011001", "10100101", "10100101", "10011001", "01000010",
                "00111100",
            ],
            [
                "00111100", "01111110", "01100110", "00111100", "00011000", "00111100", "01111110",
                "11000011",
            ],
            [
                "10000001", "10110001", "10011001", "11111111", "10011001", "10110001", "10000001",
                "00000000",
            ],
        ];
        let Some(pattern) = ICONS.get(index) else {
            return;
        };
        for (row, pixels) in pattern.iter().enumerate() {
            for (column, pixel) in pixels.bytes().enumerate() {
                if pixel == b'1' {
                    batch.fill(
                        atlas,
                        x + column as f32 * 2.0,
                        y + row as f32 * 2.0,
                        2.0,
                        2.0,
                        color,
                    );
                }
            }
        }
    }

    fn draw_launcher_bottom_navigation(&self, batch: &mut HudBatch, atlas: &HudAtlas) {
        let width = batch.width;
        let height = batch.height;
        let top = (height - 58.0).max(0.0);
        let theme = horizon_theme::BLOCKS_DARK;
        batch.fill(
            atlas,
            0.0,
            top,
            width,
            height - top,
            launcher_theme_color(theme.side),
        );
        batch.fill(
            atlas,
            0.0,
            top,
            width,
            1.0,
            launcher_theme_color(theme.rule),
        );

        let labels = ["ГЛАВНАЯ", "СБОРКИ", "МОДЫ", "АККАУНТ", "НАСТР."];
        let selected = match self.menu.launcher_page {
            LauncherPage::Home => 0,
            LauncherPage::Builds => 1,
            LauncherPage::Mods => 2,
            LauncherPage::Account => 3,
            LauncherPage::Settings => 4,
        };
        let item_width = width / labels.len() as f32;
        for (index, label) in labels.iter().enumerate() {
            let item_left = index as f32 * item_width;
            let center = item_left + item_width / 2.0;
            let active = index == selected;
            let color = if active {
                launcher_theme_color(theme.accent)
            } else {
                launcher_theme_color(theme.muted)
            };
            if active {
                batch.fill(
                    atlas,
                    item_left + (item_width - 28.0) / 2.0,
                    top + 3.0,
                    28.0,
                    2.0,
                    color,
                );
            }
            Self::launcher_draw_navigation_icon(
                batch,
                atlas,
                index,
                center - 8.0,
                top + 8.0,
                color,
            );
            launcher_navigation_text(batch, atlas, label, center, top + 34.0, color);
        }
    }

    fn draw_launcher_navigation(&self, batch: &mut HudBatch, atlas: &HudAtlas) {
        let width = batch.width;
        let height = batch.height;
        let theme = horizon_theme::BLOCKS_DARK;
        let ink = launcher_theme_color(theme.ink);
        let muted = launcher_theme_color(theme.muted);
        // draw_menu has already translated this canvas into the safe viewport.
        let usable_height = height;
        let button_x = width - 52.0;
        let button_y = 8.0;
        launcher_draw_button(
            batch,
            atlas,
            button_x,
            button_y,
            44.0,
            42.0,
            launcher_theme_color(theme.button),
            launcher_theme_color(theme.lip),
        );
        for line in 0..3 {
            batch.fill(
                atlas,
                button_x + 12.0,
                button_y + 11.0 + line as f32 * 9.0,
                20.0,
                2.0,
                ink,
            );
        }

        if self.menu.profile_name_edit.is_none()
            && self.menu.pending_delete_profile.is_none()
            && self.menu.pending_mod_delete.is_none()
        {
            self.draw_launcher_bottom_navigation(batch, atlas);
        }

        if !self.menu.launcher_sidebar_open {
            return;
        }

        let drawer_width = (width * 0.72).clamp(220.0, 280.0).min(width - 48.0);
        let drawer_left = 0.0;
        batch.fill(
            atlas,
            0.0,
            0.0,
            width,
            height,
            horizon_client::hud::rgba(0, 0, 0, 155),
        );
        batch.fill(
            atlas,
            drawer_left,
            0.0,
            drawer_width,
            usable_height,
            launcher_theme_color(theme.side),
        );
        batch.fill(
            atlas,
            drawer_left + drawer_width - 2.0,
            0.0,
            2.0,
            usable_height,
            launcher_theme_color(theme.outline),
        );
        launcher_text(batch, atlas, "HORIZON", drawer_left + 20.0, 42.0, ink, true);
        launcher_text(
            batch,
            atlas,
            "MINECRAFT RUST · 26.3",
            drawer_left + 20.0,
            64.0,
            muted,
            false,
        );
        batch.fill(
            atlas,
            drawer_left + 16.0,
            82.0,
            (drawer_width - 32.0).max(0.0),
            1.0,
            launcher_theme_color(theme.rule),
        );

        let labels = ["Главная", "Сборки", "Моды", "Аккаунт", "Настройки"];
        let selected = match self.menu.launcher_page {
            LauncherPage::Home => 0,
            LauncherPage::Builds => 1,
            LauncherPage::Mods => 2,
            LauncherPage::Account => 3,
            LauncherPage::Settings => 4,
        };
        let (nav_top, row_height, row_gap) = launcher_sidebar_layout(usable_height);
        for (index, label) in labels.iter().enumerate() {
            let y = nav_top + index as f32 * (row_height + row_gap);
            if index == selected {
                launcher_draw_card(
                    batch,
                    atlas,
                    drawer_left + 10.0,
                    y,
                    (drawer_width - 20.0).max(0.0),
                    row_height,
                    launcher_theme_color(theme.accent),
                );
            }
            let marker_color = if index == selected {
                launcher_theme_color(theme.accent)
            } else {
                muted
            };
            batch.fill(
                atlas,
                drawer_left + 22.0,
                y + (row_height - 8.0) / 2.0,
                8.0,
                8.0,
                marker_color,
            );
            launcher_text(
                batch,
                atlas,
                label,
                drawer_left + 42.0,
                launcher_button_label_y(y, row_height),
                if index == selected {
                    launcher_theme_color(theme.accent)
                } else {
                    ink
                },
                index == selected,
            );
        }

        // Keep account context available from every launcher page, like
        // Pojav's account entry in the navigation shell.
        if usable_height >= 440.0 {
            let footer_y = height - 92.0;
            batch.fill(
                atlas,
                drawer_left + 16.0,
                footer_y,
                (drawer_width - 32.0).max(0.0),
                1.0,
                launcher_theme_color(theme.rule),
            );
            let (account_label, account_kind) =
                if let Some(account) = horizon_client::auth::current() {
                    (account.name.clone(), "MICROSOFT")
                } else {
                    ("Офлайн-профиль".to_owned(), "ЛОКАЛЬНЫЙ АККАУНТ")
                };
            batch.fill(
                atlas,
                drawer_left + 18.0,
                footer_y + 16.0,
                38.0,
                38.0,
                launcher_theme_color(theme.raised),
            );
            launcher_text(
                batch,
                atlas,
                "●",
                drawer_left + 29.0,
                launcher_button_label_y(footer_y + 16.0, 38.0),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                true,
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, &account_label, drawer_width - 82.0),
                drawer_left + 66.0,
                footer_y + 16.0,
                ink,
                true,
            );
            launcher_text(
                batch,
                atlas,
                "ОТКРЫТЬ АККАУНТ",
                drawer_left + 66.0,
                footer_y + 36.0,
                launcher_theme_color(theme.accent),
                false,
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, account_kind, drawer_width - 82.0),
                drawer_left + 66.0,
                footer_y + 56.0,
                muted,
                false,
            );
        }
    }

    fn draw_launcher_home(&self, batch: &mut HudBatch, atlas: &HudAtlas) {
        let width = batch.width;
        let height = batch.height;
        let content_width = (width - 40.0).clamp(280.0, 560.0);
        let left = (width - content_width) / 2.0;
        launcher_draw_card(
            batch,
            atlas,
            left,
            24.0,
            content_width,
            68.0,
            launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
        );
        launcher_text(
            batch,
            atlas,
            &launcher_clip_text_to_width(atlas, "HORIZON", content_width - 32.0),
            left + 16.0,
            51.0,
            launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
            true,
        );
        launcher_text(
            batch,
            atlas,
            &launcher_clip_text_to_width(
                atlas,
                "MINECRAFT 26.3 · RUST EDITION",
                content_width - 32.0,
            ),
            left + 16.0,
            70.0,
            launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
            false,
        );
        // Show the active identity in the launcher shell so the account
        // destination is discoverable without opening the drawer first.
        let account_label = horizon_client::auth::current()
            .map(|account| account.name.clone())
            .unwrap_or_else(|| "Офлайн-профиль".to_owned());
        let account_kind = if horizon_client::auth::current().is_some() {
            "MICROSOFT"
        } else {
            "ЛОКАЛЬНЫЙ АККАУНТ"
        };
        if let Some((account_x, account_width)) =
            launcher_home_account_chip_layout(width, left, content_width)
        {
            let compact = account_width < 140.0;
            let (chip_y, chip_height, account_name_y, account_kind_y) =
                launcher_home_account_chip_vertical_layout(compact);
            launcher_draw_card(
                batch,
                atlas,
                account_x,
                chip_y,
                account_width,
                chip_height,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, &account_label, account_width - 20.0),
                account_x + 10.0,
                account_name_y,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                true,
            );
            if let Some(account_kind_y) = account_kind_y {
                launcher_text(
                    batch,
                    atlas,
                    account_kind,
                    account_x + 10.0,
                    account_kind_y,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                    false,
                );
            }
        }
        if let Some(profile) = self
            .menu
            .selected_profile
            .as_ref()
            .and_then(|id| self.menu.profiles.iter().find(|p| &p.id == id))
        {
            let profile_card_height = launcher_home_profile_card_height(height);
            launcher_draw_card(
                batch,
                atlas,
                left,
                112.0,
                content_width,
                profile_card_height,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
            );
            let profile_initial = profile
                .name
                .chars()
                .next()
                .unwrap_or('H')
                .to_uppercase()
                .to_string();
            if height < 390.0 {
                // Short landscape: one compact profile line, followed by Play.
                launcher_draw_card(
                    batch,
                    atlas,
                    left + 12.0,
                    123.0,
                    30.0,
                    30.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                );
                launcher_text(
                    batch,
                    atlas,
                    &profile_initial,
                    left + 21.0,
                    129.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                    true,
                );
                launcher_text(
                    batch,
                    atlas,
                    "ВЫБРАННАЯ СБОРКА",
                    left + 52.0,
                    126.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                    true,
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, &profile.name, content_width - 72.0),
                    left + 52.0,
                    144.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                    true,
                );
            } else {
                launcher_draw_card(
                    batch,
                    atlas,
                    left + 14.0,
                    126.0,
                    42.0,
                    42.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                );
                launcher_text(
                    batch,
                    atlas,
                    &profile_initial,
                    left + 27.0,
                    launcher_button_label_y(126.0, 42.0),
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                    true,
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, "ВЫБРАННАЯ СБОРКА", content_width - 88.0),
                    left + 68.0,
                    134.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                    true,
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(
                        atlas,
                        &profile.name,
                        (content_width - 88.0).max(24.0),
                    ),
                    left + 68.0,
                    160.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                    true,
                );
                let details = "Версия 26.3  ·  отдельная папка профиля";
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, details, content_width - 82.0),
                    left + 68.0,
                    184.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                    false,
                );
            }
        } else {
            launcher_draw_card(
                batch,
                atlas,
                left,
                112.0,
                content_width,
                launcher_home_profile_card_height(height),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, "НЕТ ВЫБРАННОЙ СБОРКИ", content_width - 32.0),
                left + 16.0,
                130.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                true,
            );
            if height >= 390.0 {
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(
                        atlas,
                        "Откройте раздел «Сборки», чтобы создать профиль.",
                        content_width - 32.0,
                    ),
                    left + 16.0,
                    174.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                    false,
                );
            }
        }
        // Keep progress visible on both portrait and landscape phones. The
        // previous height guard hid every status/progress detail on compact
        // iPhone layouts, leaving only the static "ЗАГРУЗКА…" button.
        if self.game_loading_started {
            // Keep the detailed loading stage visible on short landscape screens
            // as well as portrait. Anchor it to the Play control instead of using
            // fixed portrait-only coordinates that can overlap the profile card.
            let (label_y, bar_y) = launcher_home_progress_layout(height);
            let stage = match self.progress.line() {
                "Загрузка игровых ресурсов" => "Загрузка игровых ресурсов",
                "Проверка и подготовка архива" => "Проверка архива",
                "Распаковка игровых ресурсов" => "Распаковка ресурсов",
                "Проверка и распаковка архива" => {
                    "Проверка и распаковка архива"
                }
                "Loading menu" => "Подготовка меню",
                "Loading assets" => "Загрузка текстур и звуков",
                "Loading block facts" => "Подготовка блоков",
                "Loading biomes" => "Подготовка биомов",
                "Loading pack tables" => "Подготовка таблиц сборки",
                "Loading collision" => "Подготовка физики",
                "Loading items" => "Загрузка предметов",
                "Loading recipes" => "Загрузка рецептов",
                "Loading world resources" => "Подготовка игровых ресурсов",
                "World resources ready" => "Ресурсы готовы",
                other => other,
            };
            let progress_label = format!(
                "{stage} · {:.0}%",
                self.progress.fraction().clamp(0.0, 1.0) * 100.0
            );
            if launcher_home_progress_fits(height) {
                launcher_text(
                    batch,
                    atlas,
                    &progress_label,
                    left,
                    label_y,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                    true,
                );
                batch.fill(
                    atlas,
                    left,
                    bar_y,
                    content_width,
                    5.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.well),
                );
                batch.fill(
                    atlas,
                    left,
                    bar_y,
                    content_width * self.progress.fraction().clamp(0.0, 1.0),
                    5.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                );
            }
        } else if let Some(status) = self.menu.resource_install_status.as_deref() {
            if height >= 500.0 {
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, &status, content_width),
                    left,
                    246.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                    false,
                );
            } else if !self.game_loading_started {
                let (play_y, _, _) = launcher_home_button_layout(height);
                let status_y = if height < 390.0 { 94.0 } else { play_y - 22.0 };
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, &status, content_width),
                    left,
                    status_y,
                    if status.starts_with("Ошибка") || status.starts_with("Не удалось")
                    {
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.danger)
                    } else {
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.success)
                    },
                    false,
                );
            }
        }
        let (play_y, play_height, builds_y) = launcher_home_button_layout(height);
        let play_label = if self.game_loading_started {
            "ЗАГРУЗКА…"
        } else {
            "ИГРАТЬ"
        };
        let theme = horizon_theme::BLOCKS_DARK;
        let play_face = if self.game_loading_started {
            launcher_theme_color(theme.button)
        } else {
            launcher_theme_color(theme.face)
        };
        let play_lip = if self.game_loading_started {
            launcher_theme_color(theme.lip)
        } else {
            launcher_theme_color(theme.face_lip)
        };
        launcher_draw_button(
            batch,
            atlas,
            left,
            play_y,
            content_width,
            play_height,
            play_face,
            play_lip,
        );
        launcher_text(
            batch,
            atlas,
            play_label,
            left + (content_width - launcher_text_width(atlas, play_label)) / 2.0,
            launcher_button_label_y(play_y, play_height),
            launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
            true,
        );
        if !self.game_loading_started && height >= 390.0 {
            let builds_height = launcher_home_builds_height(height);
            launcher_draw_button(
                batch,
                atlas,
                left,
                builds_y,
                content_width,
                builds_height,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.button),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.lip),
            );
            launcher_text(
                batch,
                atlas,
                "УПРАВЛЕНИЕ СБОРКАМИ",
                left + (content_width - launcher_text_width(atlas, "УПРАВЛЕНИЕ СБОРКАМИ")) / 2.0,
                launcher_button_label_y(builds_y, builds_height),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                true,
            );
        }
        if height >= 500.0 {
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(
                    atlas,
                    "HORIZON LAUNCHER iOS  ·  MINECRAFT RUST 26.3",
                    content_width,
                ),
                left,
                height - 78.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                false,
            );
        }
    }

    fn draw_launcher_info(&self, batch: &mut HudBatch, atlas: &HudAtlas, page: LauncherPage) {
        let width = batch.width;
        let height = batch.height;
        let content_width = (width - 40.0).clamp(280.0, 560.0);
        let left = (width - content_width) / 2.0;
        match page {
            LauncherPage::Mods => self.draw_launcher_mods(batch, atlas),
            LauncherPage::Account => {
                let (ms_heading_y, ms_description_y, ms_code_y, account_button_y) =
                    launcher_account_layout(height);
                let (offline_card_height, offline_name_y, offline_button_y, offline_button_height) =
                    launcher_offline_account_layout(height);
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, "АККАУНТЫ И ПРОФИЛЬ", content_width),
                    left,
                    52.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                    true,
                );
                let offline_name = self
                    .menu
                    .selected_game_path(horizon_client::offline_name::FILE)
                    .and_then(|path| std::fs::read_to_string(path).ok())
                    .and_then(|text| {
                        text.lines()
                            .find_map(|line| line.strip_prefix("name:").map(str::to_owned))
                    })
                    .filter(|name| horizon_client::offline_name::is_valid(name))
                    .unwrap_or_else(|| "Player".to_owned());
                launcher_draw_card(
                    batch,
                    atlas,
                    left,
                    78.0,
                    content_width,
                    offline_card_height,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, "ЛОКАЛЬНЫЙ ПРОФИЛЬ", content_width - 28.0),
                    left + 14.0,
                    launcher_offline_account_heading_y(height),
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                    true,
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(
                        atlas,
                        &format!("Игровой ник: {offline_name}"),
                        content_width - 28.0,
                    ),
                    left + 14.0,
                    offline_name_y,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                    true,
                );
                launcher_draw_button(
                    batch,
                    atlas,
                    left + 10.0,
                    offline_button_y,
                    content_width - 20.0,
                    offline_button_height,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.button),
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.lip),
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(
                        atlas,
                        "ИЗМЕНИТЬ ОФЛАЙН-НИК",
                        content_width - 44.0,
                    ),
                    left + 22.0,
                    launcher_button_label_y(offline_button_y, offline_button_height),
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                    true,
                );
                if height < 430.0 {
                    // In short landscape viewports keep Microsoft authentication
                    // as one clear action. The detailed code/help state is available
                    // on portrait screens; the same action still starts, opens or
                    // cancels the device-code flow.
                    launcher_draw_card(
                        batch,
                        atlas,
                        left,
                        ms_heading_y - 20.0,
                        content_width,
                        account_button_y + 42.0 - (ms_heading_y - 20.0),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                    );
                    launcher_draw_button(
                        batch,
                        atlas,
                        left + 10.0,
                        account_button_y,
                        content_width - 20.0,
                        42.0,
                        if horizon_client::auth::current().is_some() {
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.danger)
                        } else {
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.face)
                        },
                        if horizon_client::auth::current().is_some() {
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.outline)
                        } else {
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.face_lip)
                        },
                    );
                    let compact_label = if horizon_client::auth::current().is_some() {
                        "ВЫЙТИ ИЗ MICROSOFT"
                    } else {
                        #[cfg(target_os = "ios")]
                        {
                            match self
                                .menu
                                .account_sign_in
                                .as_ref()
                                .map(horizon_account::SignIn::state)
                            {
                                Some(horizon_account::SignInState::Starting) => "ОТМЕНИТЬ ВХОД",
                                Some(horizon_account::SignInState::Code(_)) => {
                                    "ОТКРЫТЬ MICROSOFT.COM/LINK"
                                }
                                _ => "ВОЙТИ ЧЕРЕЗ MICROSOFT",
                            }
                        }
                        #[cfg(not(target_os = "ios"))]
                        {
                            "ВОЙТИ ЧЕРЕЗ MICROSOFT"
                        }
                    };
                    launcher_text(
                        batch,
                        atlas,
                        &launcher_clip_text_to_width(atlas, compact_label, content_width - 28.0),
                        left + 14.0,
                        launcher_button_label_y(account_button_y, 42.0),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                        true,
                    );
                } else {
                    launcher_draw_card(
                        batch,
                        atlas,
                        left,
                        ms_heading_y - 20.0,
                        content_width,
                        account_button_y + 42.0 - (ms_heading_y - 20.0),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                    );
                    if let Some(account) = horizon_client::auth::current() {
                        launcher_text(
                            batch,
                            atlas,
                            "MICROSOFT",
                            left,
                            ms_heading_y,
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                            true,
                        );
                        launcher_text(
                            batch,
                            atlas,
                            &launcher_clip_text_to_width(
                                atlas,
                                &format!("Подключён: {}", account.name),
                                content_width,
                            ),
                            left,
                            ms_description_y,
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                            true,
                        );
                        #[cfg(target_os = "ios")]
                        let account_error = self.menu.account_error.as_deref();
                        #[cfg(not(target_os = "ios"))]
                        let account_error: Option<&str> = None;
                        let hint = launcher_clip_text_to_width(
                            atlas,
                            account_error.unwrap_or("Для серверов с online-mode=true."),
                            content_width,
                        );
                        launcher_text(
                            batch,
                            atlas,
                            &hint,
                            left,
                            ms_code_y,
                            if account_error.is_some() {
                                launcher_theme_color(horizon_theme::BLOCKS_DARK.danger)
                            } else {
                                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft)
                            },
                            false,
                        );
                        launcher_draw_button(
                            batch,
                            atlas,
                            left,
                            account_button_y,
                            content_width,
                            42.0,
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.outline),
                        );
                        launcher_text(
                            batch,
                            atlas,
                            &launcher_clip_text_to_width(
                                atlas,
                                "ВЫЙТИ ИЗ MICROSOFT",
                                content_width - 28.0,
                            ),
                            left + 14.0,
                            launcher_button_label_y(account_button_y, 42.0),
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                            true,
                        );
                    } else {
                        launcher_text(
                            batch,
                            atlas,
                            "MICROSOFT",
                            left,
                            ms_heading_y,
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                            true,
                        );
                        #[cfg(target_os = "ios")]
                        {
                            match self
                                .menu
                                .account_sign_in
                                .as_ref()
                                .map(horizon_account::SignIn::state)
                            {
                                Some(horizon_account::SignInState::Starting) => {
                                    launcher_text(
                                        batch,
                                        atlas,
                                        &launcher_clip_text_to_width(
                                            atlas,
                                            "Запрашиваем код входа Microsoft…",
                                            content_width,
                                        ),
                                        left,
                                        ms_description_y,
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                                        false,
                                    );
                                    launcher_draw_button(
                                        batch,
                                        atlas,
                                        left,
                                        account_button_y,
                                        content_width,
                                        42.0,
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.outline),
                                    );
                                    launcher_text(
                                        batch,
                                        atlas,
                                        "ОТМЕНИТЬ ВХОД",
                                        left + 14.0,
                                        launcher_button_label_y(account_button_y, 42.0),
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                                        true,
                                    );
                                }
                                Some(horizon_account::SignInState::Code(code)) => {
                                    launcher_text(
                                        batch,
                                        atlas,
                                        &launcher_clip_text_to_width(
                                            atlas,
                                            "Откройте microsoft.com/link и введите:",
                                            content_width,
                                        ),
                                        left,
                                        ms_description_y,
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                                        false,
                                    );
                                    launcher_mono_text(
                                        batch,
                                        atlas,
                                        &code.user_code,
                                        left,
                                        ms_code_y,
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                                    );
                                    launcher_draw_button(
                                        batch,
                                        atlas,
                                        left,
                                        account_button_y,
                                        content_width,
                                        42.0,
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.face),
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.face_lip),
                                    );
                                    launcher_text(
                                        batch,
                                        atlas,
                                        &launcher_clip_text_to_width(
                                            atlas,
                                            "ОТКРЫТЬ MICROSOFT.COM/LINK",
                                            content_width - 28.0,
                                        ),
                                        left + 14.0,
                                        launcher_button_label_y(account_button_y, 42.0),
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                                        true,
                                    );
                                }
                                _ => {
                                    let hint = self
                                        .menu
                                        .account_error
                                        .as_deref()
                                        .unwrap_or("Войти для серверов с online-mode=true.");
                                    launcher_text(
                                        batch,
                                        atlas,
                                        &launcher_clip_text_to_width(atlas, hint, content_width),
                                        left,
                                        ms_description_y,
                                        if self.menu.account_error.is_some() {
                                            launcher_theme_color(horizon_theme::BLOCKS_DARK.danger)
                                        } else {
                                            launcher_theme_color(
                                                horizon_theme::BLOCKS_DARK.ink_soft,
                                            )
                                        },
                                        false,
                                    );
                                    launcher_draw_button(
                                        batch,
                                        atlas,
                                        left,
                                        account_button_y,
                                        content_width,
                                        42.0,
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.face),
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.face_lip),
                                    );
                                    launcher_text(
                                        batch,
                                        atlas,
                                        &launcher_clip_text_to_width(
                                            atlas,
                                            "ВОЙТИ ЧЕРЕЗ MICROSOFT",
                                            content_width - 28.0,
                                        ),
                                        left + 14.0,
                                        launcher_button_label_y(account_button_y, 42.0),
                                        launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                                        true,
                                    );
                                }
                            }
                        }
                        #[cfg(not(target_os = "ios"))]
                        {
                            launcher_text(
                                batch,
                                atlas,
                                &launcher_clip_text_to_width(
                                    atlas,
                                    "Microsoft-вход доступен в iOS-сборке.",
                                    content_width,
                                ),
                                left,
                                ms_description_y,
                                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                                false,
                            );
                        }
                    }
                }
                if let Some(name) = &self.menu.profile_name_edit {
                    // Keep the account-page editor identical to the profile-page
                    // dialog: profile_name_dialog_click uses these exact bounds for
                    // the Cancel and Save hit targets on touch devices.
                    let (dialog_x, dialog_y, dialog_width, dialog_height, button_y, button_width) =
                        launcher_profile_name_dialog_layout(width, height, content_width);
                    batch.fill(
                        atlas,
                        0.0,
                        0.0,
                        width,
                        height,
                        horizon_client::hud::rgba(0, 0, 0, 176),
                    );
                    launcher_draw_card(
                        batch,
                        atlas,
                        dialog_x,
                        dialog_y,
                        dialog_width,
                        dialog_height,
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                    );
                    launcher_text(
                        batch,
                        atlas,
                        "ИЗМЕНИТЬ ОФЛАЙН-НИК",
                        dialog_x + 14.0,
                        dialog_y + 20.0,
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                        true,
                    );
                    launcher_draw_card(
                        batch,
                        atlas,
                        dialog_x + 12.0,
                        dialog_y + 34.0,
                        dialog_width - 24.0,
                        30.0,
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                    );
                    launcher_text(
                        batch,
                        atlas,
                        &launcher_clip_text_to_width(atlas, name, dialog_width - 40.0),
                        dialog_x + 20.0,
                        launcher_button_label_y(dialog_y + 34.0, 30.0),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                        false,
                    );
                    if let Some(error) = &self.menu.profile_error {
                        let error = launcher_clip_text_to_width(atlas, error, dialog_width - 28.0);
                        launcher_text(
                            batch,
                            atlas,
                            &error,
                            dialog_x + 14.0,
                            dialog_y + 82.0,
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                            false,
                        );
                    } else {
                        launcher_text(
                            batch,
                            atlas,
                            "1–16 символов",
                            dialog_x + 14.0,
                            dialog_y + 82.0,
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                            false,
                        );
                    }

                    let cancel_x = dialog_x + 12.0;
                    let save_x = cancel_x + button_width + 8.0;
                    launcher_draw_button(
                        batch,
                        atlas,
                        cancel_x,
                        button_y,
                        button_width,
                        32.0,
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.button),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.lip),
                    );
                    launcher_text(
                        batch,
                        atlas,
                        "ОТМЕНА",
                        cancel_x + (button_width - launcher_text_width(atlas, "ОТМЕНА")) / 2.0,
                        launcher_button_label_y(button_y, 32.0),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                        true,
                    );
                    launcher_draw_button(
                        batch,
                        atlas,
                        save_x,
                        button_y,
                        button_width,
                        32.0,
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.face),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.face_lip),
                    );
                    launcher_text(
                        batch,
                        atlas,
                        "СОХРАНИТЬ",
                        save_x + (button_width - launcher_text_width(atlas, "СОХРАНИТЬ")) / 2.0,
                        launcher_button_label_y(button_y, 32.0),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                        true,
                    );
                }
            }
            LauncherPage::Settings => {
                let (game_card_y, game_button_y, resources_card_y, resources_button_y, card_height) =
                    launcher_settings_layout(height);
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, "НАСТРОЙКИ HORIZON", content_width),
                    left,
                    52.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                    true,
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(
                        atlas,
                        "Параметры приложения и игрового окружения",
                        content_width,
                    ),
                    left,
                    78.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                    false,
                );

                // Settings are grouped into separate cards, with compact
                // geometry on landscape iPhones to keep both actions visible.
                launcher_draw_card(
                    batch,
                    atlas,
                    left,
                    game_card_y,
                    content_width,
                    card_height,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, "НАСТРОЙКИ ИГРЫ", content_width - 28.0),
                    left + 14.0,
                    game_card_y + if height < 350.0 { 16.0 } else { 24.0 },
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                    true,
                );
                if (350.0..500.0).contains(&height) {
                    launcher_text(
                        batch,
                        atlas,
                        &launcher_clip_text_to_width(
                            atlas,
                            "Графика, звук, управление и другие разделы",
                            content_width - 28.0,
                        ),
                        left + 14.0,
                        game_card_y + 45.0,
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                        false,
                    );
                }
                if height >= 500.0 {
                    let categories = [
                        ("ГРАФИКА", Page::Graphics),
                        ("ЗВУК", Page::Sound),
                        ("УПРАВЛЕНИЕ", Page::Controls),
                        ("СЕНСОРНОЕ УПРАВЛЕНИЕ", Page::Touch),
                        ("ЧАТ", Page::Chat),
                        ("ДОСТУПНОСТЬ", Page::Accessibility),
                        ("КОНТРОЛЛЕР", Page::Controller),
                        ("ЯЗЫК", Page::Language),
                        ("ПАКЕТЫ РЕСУРСОВ", Page::Packs),
                        ("ШЕЙДЕРЫ", Page::ShaderPacks),
                    ];
                    let gap = 8.0;
                    let tile_width = (content_width - 36.0) / 2.0;
                    for (index, (label, _)) in categories.iter().enumerate() {
                        let column = index % 2;
                        let row = index / 2;
                        let x = left + 14.0 + column as f32 * (tile_width + gap);
                        let y = game_card_y + 48.0 + row as f32 * 30.0;
                        let color = launcher_theme_color(horizon_theme::BLOCKS_DARK.button);
                        launcher_draw_button(
                            batch,
                            atlas,
                            x,
                            y,
                            tile_width,
                            26.0,
                            color,
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.lip),
                        );
                        launcher_text(
                            batch,
                            atlas,
                            &launcher_clip_text_to_width(atlas, label, tile_width - 12.0),
                            x + 6.0,
                            launcher_button_label_y(y, 26.0),
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                            true,
                        );
                    }
                    launcher_draw_button(
                        batch,
                        atlas,
                        left + 10.0,
                        game_button_y,
                        content_width - 20.0,
                        28.0,
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.button),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.lip),
                    );
                    launcher_text(
                        batch,
                        atlas,
                        "ВСЕ НАСТРОЙКИ MINECRAFT",
                        left + 22.0,
                        launcher_button_label_y(game_button_y, 28.0),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                        true,
                    );
                } else {
                    launcher_draw_button(
                        batch,
                        atlas,
                        left + 10.0,
                        game_button_y,
                        content_width - 20.0,
                        30.0,
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.button),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.lip),
                    );
                    launcher_text(
                        batch,
                        atlas,
                        "ОТКРЫТЬ НАСТРОЙКИ MINECRAFT",
                        left + 22.0,
                        launcher_button_label_y(game_button_y, 30.0),
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                        true,
                    );
                }

                launcher_draw_card(
                    batch,
                    atlas,
                    left,
                    resources_card_y,
                    content_width,
                    launcher_settings_resource_card_height(height),
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(
                        atlas,
                        "ИГРОВЫЕ РЕСУРСЫ · 26.3",
                        content_width - 28.0,
                    ),
                    left + 14.0,
                    resources_card_y + if height < 350.0 { 16.0 } else { 24.0 },
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                    true,
                );
                let resource_hint = launcher_clip_text_to_width(
                    atlas,
                    self.menu
                        .resource_install_status
                        .as_deref()
                        .unwrap_or("Загрузка начинается только по вашему запросу."),
                    content_width - 28.0,
                );
                if height >= 350.0 {
                    launcher_text(
                        batch,
                        atlas,
                        &resource_hint,
                        left + 14.0,
                        resources_card_y + if height >= 500.0 { 48.0 } else { 44.0 },
                        launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                        false,
                    );
                }
                launcher_draw_button(
                    batch,
                    atlas,
                    left + 10.0,
                    resources_button_y,
                    content_width - 20.0,
                    30.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.face),
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.face_lip),
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, "УСТАНОВИТЬ РЕСУРСЫ", content_width - 44.0),
                    left + 22.0,
                    launcher_button_label_y(resources_button_y, 30.0),
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                    true,
                );
                if height >= 500.0 {
                    if let Some(status) = &self.menu.resource_install_status {
                        let status = launcher_clip_text_to_width(atlas, status, content_width);
                        launcher_text(
                            batch,
                            atlas,
                            &status,
                            left,
                            resources_card_y + card_height + 20.0,
                            launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
                            false,
                        );
                    }
                }
            }
            _ => {}
        }
    }

    fn draw_launcher_mods(&self, batch: &mut HudBatch, atlas: &HudAtlas) {
        let width = batch.width;
        let height = batch.height;
        let content_width = (width - 40.0).clamp(280.0, 560.0);
        let left = (width - content_width) / 2.0;
        launcher_text(
            batch,
            atlas,
            "МОДЫ",
            left,
            42.0,
            launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
            true,
        );
        let enabled_mods = self
            .menu
            .local_mods
            .iter()
            .filter(|item| item.enabled)
            .count();
        let mod_summary = format!(
            "{} пакетов · {} включено",
            self.menu.local_mods.len(),
            enabled_mods
        );
        launcher_text(
            batch,
            atlas,
            &mod_summary,
            left,
            66.0,
            launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
            false,
        );
        let Some(profile) = self
            .menu
            .selected_profile
            .as_ref()
            .and_then(|id| self.menu.profiles.iter().find(|profile| &profile.id == id))
        else {
            launcher_text(
                batch,
                atlas,
                "Сначала выберите или создайте сборку.",
                left,
                112.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                false,
            );
            return;
        };
        if self.menu.pending_mod_toggle.is_none() {
            let (header_y, header_height, profile_label_y, hint_y) =
                launcher_mod_header_layout(height);
            batch.fill(
                atlas,
                left,
                header_y,
                content_width,
                header_height,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.well),
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(
                    atlas,
                    &format!("СБОРКА: {}", profile.name),
                    content_width - 20.0,
                ),
                left + 10.0,
                profile_label_y,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                true,
            );
            launcher_text(
                batch,
                atlas,
                "Нажмите на пакет, чтобы проверить разрешения и состояние.",
                left,
                hint_y,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                false,
            );
        }
        if let Some(id) = self.menu.pending_mod_toggle.as_deref() {
            let Some(item) = self
                .menu
                .local_mods
                .iter()
                .find(|item| item.id.as_deref() == Some(id))
            else {
                launcher_text(
                    batch,
                    atlas,
                    "Пакет больше не найден. Вернитесь к списку.",
                    left,
                    128.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                    false,
                );
                return;
            };
            let title = format!(
                "{}  ·  {}",
                item.title,
                item.version.as_deref().unwrap_or("версия не указана")
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, &title, content_width),
                left,
                108.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                true,
            );
            if let Some(error) = &self.menu.profile_error {
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, error, content_width),
                    left,
                    124.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                    false,
                );
            }
            let detail_width = content_width - 24.0;
            let lines = local_mod_detail_lines(item, atlas, detail_width);
            let list_top = 142.0;
            let line_height = 18.0;
            let button_y = launcher_mod_detail_button_y(height);
            let delete_confirm = self.menu.pending_mod_delete.as_deref() == Some(id);
            let capacity = launcher_mod_detail_visible_lines(height);
            let scroll_hint_needed = !delete_confirm && capacity >= 2 && lines.len() > capacity;
            let visible = if delete_confirm && capacity < 2 {
                0
            } else if delete_confirm || scroll_hint_needed {
                capacity.saturating_sub(1)
            } else {
                capacity.max(1)
            };
            let max_scroll = lines.len().saturating_sub(visible.max(1));
            let scroll = self.menu.mod_details_scroll.min(max_scroll);
            for (index, line) in lines.iter().skip(scroll).take(visible).enumerate() {
                launcher_text(
                    batch,
                    atlas,
                    line,
                    left + 12.0,
                    list_top + index as f32 * line_height,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                    false,
                );
            }
            if delete_confirm {
                launcher_text(
                    batch,
                    atlas,
                    "Повторное нажатие удалит пакет из этой сборки.",
                    left,
                    button_y - 20.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                    false,
                );
            } else if scroll_hint_needed {
                launcher_text(
                    batch,
                    atlas,
                    &format!("Прокрутка: {}/{}", scroll + 1, max_scroll + 1),
                    left + content_width - 120.0,
                    button_y - 20.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                    false,
                );
            }
            let button_gap = 8.0;
            let button_width = (content_width - 2.0 * button_gap) / 3.0;
            let button_x = [
                left,
                left + button_width + button_gap,
                left + 2.0 * (button_width + button_gap),
            ];
            let theme = horizon_theme::BLOCKS_DARK;
            let fills = [
                launcher_theme_color(theme.button),
                if delete_confirm {
                    launcher_theme_color(theme.danger)
                } else {
                    launcher_theme_color(theme.button)
                },
                launcher_theme_color(theme.panel),
            ];
            let lips = [
                launcher_theme_color(theme.lip),
                launcher_theme_color(theme.outline),
                launcher_theme_color(theme.outline),
            ];
            for index in 0..3 {
                launcher_draw_button(
                    batch,
                    atlas,
                    button_x[index],
                    button_y,
                    button_width,
                    42.0,
                    fills[index],
                    lips[index],
                );
            }
            let action = if item.enabled { "ВЫКЛ." } else { "ВКЛ." };
            for (index, label, color) in [
                (
                    0,
                    action,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                ),
                (
                    1,
                    if delete_confirm {
                        "УДАЛИТЬ?"
                    } else {
                        "УДАЛИТЬ"
                    },
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                ),
                (
                    2,
                    "НАЗАД",
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                ),
            ] {
                let text_x =
                    button_x[index] + (button_width - launcher_text_width(atlas, label)) / 2.0;
                launcher_text(
                    batch,
                    atlas,
                    label,
                    text_x,
                    launcher_button_label_y(button_y, 42.0),
                    color,
                    true,
                );
            }
            if delete_confirm {
                launcher_text(
                    batch,
                    atlas,
                    "Повторное нажатие удалит пакет из этой сборки.",
                    left,
                    button_y - 10.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                    false,
                );
            }
            return;
        }
        let list_top = launcher_mod_list_top(height);
        let row_height = launcher_mod_row_height(height);
        let row_gap = 8.0;
        let visible = launcher_mod_visible_rows(height);
        let max_scroll = self.menu.local_mods.len().saturating_sub(visible.max(1));
        let scroll = self.menu.local_mod_scroll.min(max_scroll);
        for (index, item) in self
            .menu
            .local_mods
            .iter()
            .skip(scroll)
            .take(visible.max(1))
            .enumerate()
        {
            let y = list_top + index as f32 * (row_height + row_gap);
            let row_accent = if item.problem.is_some() {
                launcher_theme_color(horizon_theme::BLOCKS_DARK.danger)
            } else if item.enabled {
                launcher_theme_color(horizon_theme::BLOCKS_DARK.success)
            } else {
                launcher_theme_color(horizon_theme::BLOCKS_DARK.rule)
            };
            launcher_draw_card(batch, atlas, left, y, content_width, row_height, row_accent);
            batch.fill(
                atlas,
                left,
                y,
                content_width,
                1.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.rule),
            );
            let accent = if item.problem.is_some() {
                launcher_theme_color(horizon_theme::BLOCKS_DARK.danger)
            } else if item.enabled {
                launcher_theme_color(horizon_theme::BLOCKS_DARK.success)
            } else {
                launcher_theme_color(horizon_theme::BLOCKS_DARK.muted)
            };
            batch.fill(atlas, left, y, 3.0, row_height, accent);
            let title = match &item.version {
                Some(version) => format!("{}  ·  {}", item.title, version),
                None => item.title.clone(),
            };
            let title = launcher_clip_text_to_width(atlas, &title, content_width - 112.0);
            launcher_text(
                batch,
                atlas,
                &title,
                left + 12.0,
                launcher_mod_row_text_layout(y, height < 350.0).0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                true,
            );
            let status = if let Some(problem) = &item.problem {
                let error = launcher_clip_text_to_width(atlas, problem, content_width - 112.0);
                launcher_text(
                    batch,
                    atlas,
                    &error,
                    left + 12.0,
                    launcher_mod_row_text_layout(y, height < 350.0).1,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                    false,
                );
                "ОШИБКА"
            } else if item.enabled {
                "ВКЛЮЧЁН"
            } else {
                "ВЫКЛЮЧЕН"
            };
            let status_color = if item.problem.is_some() {
                launcher_theme_color(horizon_theme::BLOCKS_DARK.danger)
            } else if item.enabled {
                launcher_theme_color(horizon_theme::BLOCKS_DARK.success)
            } else {
                launcher_theme_color(horizon_theme::BLOCKS_DARK.muted)
            };
            launcher_text(
                batch,
                atlas,
                status,
                left + content_width - 88.0,
                launcher_mod_row_text_layout(y, height < 350.0).0,
                status_color,
                true,
            );
            if item.problem.is_none() {
                let detail = if item.capabilities.is_empty() {
                    format!("{} · без дополнительных разрешений", item.side)
                } else {
                    format!(
                        "{} · {} разрешений · нажмите для просмотра",
                        item.side,
                        item.capabilities.len()
                    )
                };
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, &detail, content_width - 24.0),
                    left + 12.0,
                    launcher_mod_row_text_layout(y, height < 350.0).1,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                    false,
                );
            }
        }
        if self.menu.local_mods.is_empty() {
            launcher_text(
                batch,
                atlas,
                "Нет установленных пакетов .hmod.",
                left + 12.0,
                launcher_button_label_y(list_top, row_height),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                false,
            );
        }
        if let Some(error) = &self.menu.profile_error {
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, error, content_width),
                left,
                launcher_profile_status_y(height),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                false,
            );
        }
        if self.menu.profile_error.is_none() && self.menu.local_mods.len() > visible.max(1) {
            let hint = format!("Прокрутка: {}/{}", scroll + 1, max_scroll + 1);
            launcher_text(
                batch,
                atlas,
                &hint,
                left + content_width - 112.0,
                height - 112.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                false,
            );
        }
        let folder_button_y = launcher_mod_folder_button_y(height);
        #[cfg(target_os = "ios")]
        {
            let half_width = content_width / 2.0;
            for (x, label, color) in [
                (
                    left,
                    "ИМПОРТ .HMOD",
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                ),
                (
                    left + half_width + 2.0,
                    "ПАПКА МОДОВ",
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.button),
                ),
            ] {
                let button_width = half_width - 2.0;
                launcher_draw_button(
                    batch,
                    atlas,
                    x,
                    folder_button_y,
                    button_width,
                    26.0,
                    color,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.lip),
                );
                launcher_text(
                    batch,
                    atlas,
                    label,
                    x + (button_width - launcher_text_width(atlas, label)) / 2.0,
                    launcher_button_label_y(folder_button_y, 26.0),
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                    true,
                );
            }
        }
        #[cfg(not(target_os = "ios"))]
        {
            launcher_draw_button(
                batch,
                atlas,
                left,
                folder_button_y,
                content_width,
                26.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.button),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.lip),
            );
            let folder_label = "ОТКРЫТЬ ПАПКУ МОДОВ";
            launcher_text(
                batch,
                atlas,
                folder_label,
                left + (content_width - launcher_text_width(atlas, folder_label)) / 2.0,
                launcher_button_label_y(folder_button_y, 26.0),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                true,
            );
        }
    }

    fn draw_profile_manager(&self, batch: &mut HudBatch, atlas: &HudAtlas) {
        let width = batch.width;
        let height = batch.height;
        let content_width = (width - 40.0).clamp(280.0, 560.0);
        let left = (width - content_width) / 2.0;
        launcher_text(
            batch,
            atlas,
            "СБОРКИ",
            28.0,
            42.0,
            launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
            true,
        );
        launcher_text(
            batch,
            atlas,
            &launcher_clip_text_to_width(
                atlas,
                &launcher_builds_subtitle(self.menu.profiles.len(), width),
                (left + content_width - 144.0).max(80.0),
            ),
            28.0,
            66.0,
            launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
            false,
        );
        let card_height = launcher_profile_card_height(height);
        let card_gap = 8.0;
        let list_top = launcher_profile_list_top(height);
        let has_status = self.menu.profile_error.is_some() && self.menu.profile_name_edit.is_none();
        let visible = launcher_profile_visible_rows(height, has_status);
        let max_scroll = self.menu.profiles.len().saturating_sub(visible.max(1));
        let scroll = self.menu.profile_scroll.min(max_scroll);
        for (index, profile) in self
            .menu
            .profiles
            .iter()
            .skip(scroll)
            .take(visible)
            .enumerate()
        {
            let y = list_top + index as f32 * (card_height + card_gap);
            let selected = self.menu.selected_profile.as_deref() == Some(&profile.id);
            launcher_draw_card(
                batch,
                atlas,
                left,
                y,
                content_width,
                card_height,
                if selected {
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.accent)
                } else {
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.button)
                },
            );
            let compact = height < 350.0;
            let avatar_size = if compact { 28.0 } else { 36.0 };
            let avatar_x = left + 12.0;
            let avatar_y = y + (card_height - avatar_size) / 2.0;
            batch.fill(
                atlas,
                avatar_x,
                avatar_y,
                avatar_size,
                avatar_size,
                if selected {
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.raised)
                } else {
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.well)
                },
            );
            let initial = profile
                .name
                .chars()
                .next()
                .unwrap_or('M')
                .to_uppercase()
                .to_string();
            launcher_text(
                batch,
                atlas,
                &initial,
                avatar_x + if compact { 10.0 } else { 13.0 },
                launcher_button_label_y(avatar_y, avatar_size),
                horizon_client::hud::rgba(225, 235, 248, 255),
                true,
            );
            let (name_y, summary_y) = launcher_profile_row_text_layout(y, compact);
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(
                    atlas,
                    &profile.name,
                    (content_width - 58.0 - if selected { 88.0 } else { 12.0 }).max(24.0),
                ),
                left + 58.0,
                name_y,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                true,
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(
                    atlas,
                    &launcher_profile_summary(profile, content_width),
                    (content_width - 70.0 - if selected { 84.0 } else { 12.0 }).max(24.0),
                ),
                left + 58.0,
                summary_y,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                false,
            );
            if selected {
                let badge_y = y + if compact { 4.0 } else { 12.0 };
                let badge_height = if compact { 18.0 } else { 24.0 };
                batch.fill(
                    atlas,
                    left + content_width - 82.0,
                    badge_y,
                    72.0,
                    badge_height,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.success),
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(atlas, "ВЫБРАНА", 60.0),
                    left + content_width - 76.0,
                    launcher_button_label_y(badge_y, badge_height),
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                    true,
                );
            }
        }
        if self.menu.profiles.is_empty() {
            batch.fill(
                atlas,
                left,
                list_top,
                content_width,
                if height < 350.0 { 48.0 } else { 112.0 },
                launcher_theme_color(horizon_theme::BLOCKS_DARK.panel),
            );
            batch.fill(
                atlas,
                left,
                list_top,
                3.0,
                if height < 350.0 { 48.0 } else { 112.0 },
                launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, "СБОРОК ПОКА НЕТ", content_width - 32.0),
                left + 16.0,
                if height < 350.0 {
                    launcher_button_label_y(list_top, 48.0)
                } else {
                    list_top + 30.0
                },
                horizon_client::hud::rgba(240, 244, 250, 255),
                true,
            );
            if height >= 350.0 {
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(
                        atlas,
                        "Нажмите «СОЗДАТЬ», чтобы начать.",
                        content_width - 32.0,
                    ),
                    left + 16.0,
                    list_top + 58.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                    false,
                );
                launcher_text(
                    batch,
                    atlas,
                    &launcher_clip_text_to_width(
                        atlas,
                        "Настройки и миры хранятся отдельно.",
                        content_width - 32.0,
                    ),
                    left + 16.0,
                    list_top + 80.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                    false,
                );
            }
        }
        if let Some((thumb_y, thumb_height)) =
            launcher_profile_scrollbar_layout(height, has_status, self.menu.profiles.len(), scroll)
        {
            let track_top = launcher_profile_list_top(height);
            let track_bottom = launcher_build_actions_y(height) - 12.0;
            batch.fill(
                atlas,
                left + content_width - 3.0,
                track_top,
                3.0,
                (track_bottom - track_top).max(24.0),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.outline),
            );
            batch.fill(
                atlas,
                left + content_width - 3.0,
                thumb_y,
                3.0,
                thumb_height,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
            );
        }
        if self.menu.profile_name_edit.is_none()
            && let Some(error) = &self.menu.profile_error
        {
            let error = launcher_clip_text_to_width(atlas, error, content_width);
            launcher_text(
                batch,
                atlas,
                &error,
                left,
                launcher_build_actions_y(height) - 18.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                false,
            );
        }
        // Pojav keeps profile creation in the navigation/header area; the
        // remaining actions operate on the selected profile.
        let create_x = left + content_width - 104.0;
        launcher_draw_button(
            batch,
            atlas,
            create_x,
            58.0,
            104.0,
            42.0,
            launcher_theme_color(horizon_theme::BLOCKS_DARK.face),
            launcher_theme_color(horizon_theme::BLOCKS_DARK.face_lip),
        );
        launcher_text(
            batch,
            atlas,
            "+",
            create_x + 13.0,
            launcher_button_label_y(58.0, 42.0),
            launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
            true,
        );
        launcher_text(
            batch,
            atlas,
            if width < 360.0 {
                "НОВАЯ"
            } else {
                "СОЗДАТЬ"
            },
            create_x + 36.0,
            launcher_button_label_y(58.0, 42.0),
            horizon_client::hud::rgba(230, 240, 252, 255),
            true,
        );

        let actions_y = launcher_build_actions_y(height);
        let action_gap = 8.0;
        let action_width = (content_width - action_gap * 4.0) / 5.0;
        let has_selected_profile = self.menu.selected_profile.is_some();
        let theme = horizon_theme::BLOCKS_DARK;
        let actions = [
            (
                "Копия",
                launcher_theme_color(theme.button),
                launcher_theme_color(theme.lip),
            ),
            (
                "Имя",
                launcher_theme_color(theme.button),
                launcher_theme_color(theme.lip),
            ),
            (
                "Удалить",
                launcher_theme_color(theme.danger),
                launcher_theme_color(theme.outline),
            ),
            (
                "Настр.",
                launcher_theme_color(theme.button),
                launcher_theme_color(theme.lip),
            ),
            (
                "Играть",
                launcher_theme_color(theme.face),
                launcher_theme_color(theme.face_lip),
            ),
        ];
        for (index, (label, top, bottom)) in actions.iter().enumerate() {
            let x = left + index as f32 * (action_width + action_gap);
            let (top, bottom) = if has_selected_profile {
                (*top, *bottom)
            } else {
                (
                    launcher_theme_color(theme.panel),
                    launcher_theme_color(theme.outline),
                )
            };
            launcher_draw_button(batch, atlas, x, actions_y, action_width, 52.0, top, bottom);
            let text_width = launcher_text_width(atlas, label);
            launcher_text(
                batch,
                atlas,
                label,
                x + (action_width - text_width) / 2.0,
                launcher_button_label_y(actions_y, 52.0),
                if has_selected_profile {
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face)
                } else {
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.muted)
                },
                true,
            );
        }
        if let Some(id) = &self.menu.pending_delete_profile {
            let profile_name = self
                .menu
                .profiles
                .iter()
                .find(|profile| &profile.id == id)
                .map(|profile| profile.name.as_str())
                .unwrap_or("эта сборка");
            batch.fill(
                atlas,
                0.0,
                0.0,
                width,
                height,
                horizon_client::hud::rgba(0, 0, 0, 190),
            );
            let dialog_width = (content_width - 24.0).max(260.0);
            let dialog_x = (width - dialog_width) / 2.0;
            let dialog_y = (height - 164.0) / 2.0;
            launcher_draw_card(
                batch,
                atlas,
                dialog_x,
                dialog_y,
                dialog_width,
                164.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, "УДАЛИТЬ СБОРКУ?", dialog_width - 28.0),
                dialog_x + 14.0,
                dialog_y + 26.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                true,
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, profile_name, dialog_width - 28.0),
                dialog_x + 14.0,
                dialog_y + 54.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                true,
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(
                    atlas,
                    "Миры, настройки и файлы этой сборки",
                    dialog_width - 28.0,
                ),
                dialog_x + 14.0,
                dialog_y + 78.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                false,
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(
                    atlas,
                    "будут удалены без возможности восстановления.",
                    dialog_width - 28.0,
                ),
                dialog_x + 14.0,
                dialog_y + 98.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink_soft),
                false,
            );
            let button_y = dialog_y + 116.0;
            let button_width = (dialog_width - 42.0) / 2.0;
            batch.fill(
                atlas,
                dialog_x + 14.0,
                button_y,
                button_width,
                36.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.button),
            );
            launcher_text(
                batch,
                atlas,
                "ОТМЕНА",
                dialog_x + 22.0,
                button_y + 23.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                true,
            );
            let delete_button_x = dialog_x + 28.0 + button_width;
            batch.fill(
                atlas,
                delete_button_x,
                button_y,
                button_width,
                36.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, "УДАЛИТЬ", button_width - 16.0),
                delete_button_x + 8.0,
                button_y + 23.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                true,
            );
        }
        if let Some(name) = &self.menu.profile_name_edit {
            let (dialog_x, dialog_y, dialog_width, dialog_height, button_y, button_width) =
                launcher_profile_name_dialog_layout(width, height, content_width);
            batch.fill(
                atlas,
                0.0,
                0.0,
                width,
                height,
                horizon_client::hud::rgba(0, 0, 0, 176),
            );
            launcher_draw_card(
                batch,
                atlas,
                dialog_x,
                dialog_y,
                dialog_width,
                dialog_height,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.accent),
            );
            let heading = match self.menu.profile_name_mode {
                ProfileNameMode::Rename => "ПЕРЕИМЕНОВАТЬ СБОРКУ",
                ProfileNameMode::Create => "НОВАЯ СБОРКА",
                ProfileNameMode::Duplicate => "КОПИЯ СБОРКИ",
                ProfileNameMode::OfflineName => "ИЗМЕНИТЬ ОФЛАЙН-НИК",
            };
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, heading, dialog_width - 28.0),
                dialog_x + 14.0,
                dialog_y + 20.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.ink),
                true,
            );
            batch.fill(
                atlas,
                dialog_x + 12.0,
                dialog_y + 34.0,
                dialog_width - 24.0,
                30.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.well),
            );
            launcher_text(
                batch,
                atlas,
                &launcher_clip_text_to_width(atlas, name, dialog_width - 40.0),
                dialog_x + 20.0,
                launcher_button_label_y(dialog_y + 34.0, 30.0),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                false,
            );
            if let Some(error) = &self.menu.profile_error {
                let error = launcher_clip_text_to_width(atlas, error, dialog_width - 28.0);
                launcher_text(
                    batch,
                    atlas,
                    &error,
                    dialog_x + 14.0,
                    dialog_y + 82.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.danger),
                    false,
                );
            } else {
                let limit = launcher_profile_name_character_limit(self.menu.profile_name_mode);
                let count = name.chars().count();
                let hint = if self.menu.profile_name_mode == ProfileNameMode::OfflineName {
                    format!("{count}/{limit} символов")
                } else {
                    format!("{count}/{limit} символов")
                };
                launcher_text(
                    batch,
                    atlas,
                    &hint,
                    dialog_x + 14.0,
                    dialog_y + 82.0,
                    launcher_theme_color(horizon_theme::BLOCKS_DARK.muted),
                    false,
                );
            }

            let cancel_x = dialog_x + 12.0;
            let save_x = cancel_x + button_width + 8.0;
            launcher_draw_button(
                batch,
                atlas,
                cancel_x,
                button_y,
                button_width,
                32.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.button),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.lip),
            );
            launcher_text(
                batch,
                atlas,
                "ОТМЕНА",
                cancel_x + (button_width - launcher_text_width(atlas, "ОТМЕНА")) / 2.0,
                launcher_button_label_y(button_y, 32.0),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                true,
            );
            launcher_draw_button(
                batch,
                atlas,
                save_x,
                button_y,
                button_width,
                32.0,
                launcher_theme_color(horizon_theme::BLOCKS_DARK.face),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.face_lip),
            );
            launcher_text(
                batch,
                atlas,
                "СОХРАНИТЬ",
                save_x + (button_width - launcher_text_width(atlas, "СОХРАНИТЬ")) / 2.0,
                launcher_button_label_y(button_y, 32.0),
                launcher_theme_color(horizon_theme::BLOCKS_DARK.on_face),
                true,
            );
        }
    }

    pub(super) fn restart_menu_resources(&mut self) -> Result<()> {
        if !self.menu.reload_packs || self.loaded.is_none() {
            return Ok(());
        }
        if let Some(Ok(loaded)) = &mut self.loaded {
            if let Some(loader) = &loaded.rest_loader
                && !loader.ready()?
            {
                return Ok(());
            }
            if let Some(loader) = loaded.rest_loader.take()
                && let Err(error) = loader.finish()
            {
                log::warn!("Horizon: replaced resource generation failed: {error}");
            }
        }
        self.loaded = None;
        if let Some(handle) = self.handle.take() {
            handle.join().map_err(|_| "resource loader panicked")?;
        }
        self.progress = Progress::new();
        let options = self.options.as_ref().ok_or("loading already finished")?;
        let (receiver, handle) = spawn_loader(
            options,
            &self.settings,
            &self.vanilla_root,
            &self.menu.selected_game_dir()?,
            self.started,
            &self.progress,
        )?;
        self.receiver = receiver;
        self.handle = Some(handle);
        self.menu.reload_packs = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iphone_landscape_safe_area_insets_convert_to_hud_coordinates() {
        let insets = launcher_safe_insets_to_hud([0.0, 47.0, 21.0, 47.0], 3.0, 4.0);
        assert_eq!(insets, [0.0, 35.25, 15.75, 35.25]);
        assert_eq!(launcher_safe_insets_to_hud([0.0; 4], 3.0, 4.0), [0.0; 4]);
    }

    #[test]
    fn iphone_portrait_safe_area_keeps_launcher_content_inside_the_390pt_viewport() {
        // iPhone 12-class portrait: 390 × 844 HUD points, with the notch and
        // home indicator excluded from the interactive content rectangle.
        let insets = launcher_safe_insets_to_hud([47.0, 0.0, 34.0, 0.0], 3.0, 3.0);
        assert_eq!(insets, [47.0, 0.0, 34.0, 0.0]);
        let width = 390.0 - insets[1] - insets[3];
        let height = 844.0 - insets[0] - insets[2];
        assert_eq!((width, height), (390.0, 763.0));
        assert_eq!(launcher_topbar_height(844.0, insets[0]), 103.0);
        assert_eq!(launcher_topbar_height(293.0, 0.0), 56.0);

        let bottom_limit = height - 70.0;
        let (play_y, play_height, builds_y) = launcher_home_button_layout(height);
        assert!(play_y + play_height <= builds_y);
        assert!(builds_y + launcher_home_builds_height(height) <= bottom_limit);

        let profile_actions_y = launcher_build_actions_y(height);
        let profile_rows = launcher_profile_visible_rows(height, false);
        assert!(profile_rows >= 1);
        let profile_last_bottom = launcher_profile_list_top(height)
            + (profile_rows - 1) as f32 * (launcher_profile_card_height(height) + 8.0)
            + launcher_profile_card_height(height);
        assert!(profile_last_bottom + 8.0 <= profile_actions_y);
        assert!(profile_actions_y + 52.0 <= bottom_limit);

        let mod_folder_y = launcher_mod_folder_button_y(height);
        let mod_rows = launcher_mod_visible_rows(height);
        assert!(mod_rows >= 1);
        let mod_last_bottom = launcher_mod_list_top(height)
            + (mod_rows - 1) as f32 * (launcher_mod_row_height(height) + 8.0)
            + launcher_mod_row_height(height);
        assert!(mod_last_bottom + 8.0 <= mod_folder_y);
        assert!(mod_folder_y + 26.0 <= height - 58.0 - 6.0);

        let (_, _, _, account_button_y) = launcher_account_layout(height);
        assert!(account_button_y + 42.0 <= bottom_limit);

        let (_, game_button_y, resources_card_y, resources_button_y, card_height) =
            launcher_settings_layout(height);
        assert!(game_button_y + 30.0 <= resources_card_y);
        assert!(resources_button_y + 30.0 <= bottom_limit);
        assert!(card_height >= 68.0);

        let (nav_top, nav_height, nav_gap) = launcher_sidebar_layout(height);
        assert!(nav_top + 5.0 * nav_height + 4.0 * nav_gap <= bottom_limit);

        let content_width = (width - 40.0).clamp(280.0, 560.0);
        let (dialog_x, dialog_y, dialog_width, dialog_height, button_y, button_width) =
            launcher_profile_name_dialog_layout(width, height, content_width);
        assert!(dialog_x >= 8.0 && dialog_x + dialog_width <= width - 8.0);
        assert!(dialog_y >= 0.0 && dialog_y + dialog_height <= height);
        assert!(button_y + 32.0 <= dialog_y + dialog_height);
        assert!(button_width >= 100.0);
    }

    #[test]
    fn geist_mod_detail_wrapping_keeps_cyrillic_and_long_file_names_inside_the_card() {
        let atlas = HudAtlas::build(std::path::Path::new(
            "/nonexistent/horizon-mod-wrap-test-assets",
        ))
        .unwrap();
        let width = 148.0;
        let prose = launcher_wrap_text(
            &atlas,
            "Описание: этот мод добавляет дополнительные интерфейсные возможности.",
            width,
        );
        assert!(prose.len() > 1);
        assert!(
            prose
                .iter()
                .all(|line| launcher_clip_width(&atlas, line) <= width + 0.01)
        );
        assert!(prose.join(" ").contains("Описание:"));
        assert!(prose.join(" ").contains("возможности."));

        let filename = "very_long_mod_package_identifier_26_3_release.hmod";
        let chunks = launcher_wrap_text(&atlas, filename, 72.0);
        assert!(chunks.len() > 1);
        assert_eq!(chunks.concat(), filename);
        assert!(
            chunks
                .iter()
                .all(|line| launcher_clip_width(&atlas, line) <= 72.0 + 0.01)
        );
    }

    #[test]
    fn compact_build_status_uses_reserved_space_above_action_bar() {
        for height in [277.25_f32, 280.0, 291.0, 320.0, 375.0, 390.0, 844.0] {
            let actions_y = launcher_build_actions_y(height);
            let status_y = launcher_profile_status_y(height);
            assert!(status_y >= launcher_profile_list_top(height));
            assert!(status_y + 18.0 <= actions_y - 6.0);

            let visible = launcher_profile_visible_rows(height, true);
            if visible > 0 {
                let last_bottom = launcher_profile_list_top(height)
                    + (visible - 1) as f32 * (launcher_profile_card_height(height) + 8.0)
                    + launcher_profile_card_height(height);
                assert!(last_bottom + 8.0 <= status_y);
            }
        }
        assert_eq!(launcher_profile_visible_rows(277.25, true), 0);
    }

    #[test]
    fn iphone_landscape_safe_area_keeps_short_controls_inside_the_viewport() {
        // iPhone 12 landscape: 633 × 293 logical HUD units before UIKit
        // insets, then 562.5 × 277.25 after the side and home-indicator areas.
        let insets = launcher_safe_insets_to_hud([0.0, 47.0, 21.0, 47.0], 3.0, 4.0);
        assert_eq!(insets, [0.0, 35.25, 15.75, 35.25]);
        let width = 633.0 - insets[1] - insets[3];
        let height = 293.0 - insets[0] - insets[2];
        assert!((width - 562.5).abs() < 0.001);
        assert!((height - 277.25).abs() < 0.001);

        let bottom_navigation_top = height - 58.0;
        let actions_top = launcher_build_actions_y(height);
        let profile_rows = launcher_profile_visible_rows(height, false);
        assert_eq!(profile_rows, 1);
        let profile_bottom =
            launcher_profile_list_top(height) + launcher_profile_card_height(height);
        assert!(profile_bottom + 8.0 <= actions_top);
        assert!(actions_top + 52.0 <= bottom_navigation_top - 12.0);

        let mod_rows = launcher_mod_visible_rows(height);
        assert_eq!(mod_rows, 1);
        let mod_bottom = launcher_mod_list_top(height) + launcher_mod_row_height(height);
        let mod_folder_y = launcher_mod_folder_button_y(height);
        assert!(mod_bottom + 8.0 <= mod_folder_y);
        assert!(mod_folder_y + 26.0 <= bottom_navigation_top - 6.0);

        let (section_y, _, _, account_button_y) = launcher_account_layout(height);
        assert!(section_y - 20.0 >= 78.0 + launcher_offline_account_layout(height).0);
        assert!(account_button_y + 42.0 <= bottom_navigation_top - 12.0);
        assert_eq!(account_button_y, 165.25);
        let mod_detail_button_y = launcher_mod_detail_button_y(height);
        assert!(mod_detail_button_y + 42.0 <= bottom_navigation_top - 12.0);

        let (_, game_button_y, resources_card_y, resources_button_y, card_height) =
            launcher_settings_layout(height);
        assert!(game_button_y + 30.0 <= resources_card_y);
        assert!(resources_button_y + 30.0 <= bottom_navigation_top);
        assert!(resources_card_y + card_height <= bottom_navigation_top);
    }

    #[test]
    fn home_account_chip_fits_iphone_widths_without_overlapping_menu_trigger() {
        assert_eq!(launcher_home_account_chip_layout(389.0, 20.0, 349.0), None);
        for (width, expected_chip_width) in [
            (390.0_f32, 100.0_f32),
            (420.0_f32, 126.0_f32),
            (480.0_f32, 126.0_f32),
            (520.0_f32, 154.0_f32),
            (844.0_f32, 154.0_f32),
        ] {
            let content_width = (width - 40.0).clamp(280.0, 560.0);
            let left = (width - content_width) / 2.0;
            let (x, chip_width) =
                launcher_home_account_chip_layout(width, left, content_width).unwrap();
            let menu_left = width - 52.0;
            assert_eq!(chip_width, expected_chip_width);
            assert!(
                x >= left + 210.0,
                "account chip must not cover the Horizon title"
            );
            assert!(
                x + chip_width <= menu_left - 8.0,
                "account chip and menu trigger must have an 8 pt gap"
            );
            assert!(x + chip_width <= left + content_width - 12.0);
        }
    }

    #[test]
    fn compact_sidebar_keeps_all_destinations_inside_the_viewport() {
        let height = 291.0;
        let (top, row_height, gap) = launcher_sidebar_layout(height);
        let bottom = top + 5.0 * row_height + 4.0 * gap;
        assert!(top >= 82.0, "sidebar items must remain below the header");
        assert!(
            bottom <= height - 12.0,
            "last navigation item must remain visible"
        );
        assert!(row_height >= 26.0, "navigation rows must remain tappable");
    }

    #[test]
    fn sidebar_account_shortcut_has_its_own_tap_area() {
        for height in [440.0, 568.0, 844.0] {
            let (nav_top, row_height, row_gap) = launcher_sidebar_layout(height);
            let nav_bottom = nav_top + 5.0 * row_height + 4.0 * row_gap;
            let footer_top = height - 92.0;
            assert!(footer_top > nav_bottom);
            assert!(footer_top + 16.0 + 38.0 <= height);
            assert!(footer_top >= 0.0);
        }
    }

    #[test]
    fn compact_account_sections_do_not_overlap_or_leave_the_viewport() {
        for height in [291.0, 320.0, 375.0, 390.0, 420.0] {
            let (card_height, _, offline_button_y, offline_button_height) =
                launcher_offline_account_layout(height);
            let offline_card_bottom = 78.0 + card_height;
            assert!(offline_button_y + offline_button_height <= offline_card_bottom);
            let offline_name_y = launcher_offline_account_layout(height).1;
            assert!(
                offline_name_y + 18.0 <= offline_button_y,
                "offline nickname and action must not overlap"
            );

            let (section_y, description_y, code_y, account_button_y) =
                launcher_account_layout(height);
            assert!(section_y - 20.0 >= offline_card_bottom);
            if height < 430.0 {
                // Compact landscape replaces the help/code copy with a single
                // action row so the panel cannot collide with navigation.
                if height < 350.0 {
                    assert_eq!(account_button_y, 174.0);
                } else {
                    assert_eq!(account_button_y, 188.0);
                }
                assert!(account_button_y >= section_y - 20.0);
                assert!(account_button_y + 42.0 <= height - 58.0 - 12.0);
            } else {
                assert!(description_y < code_y);
                assert!(code_y + 18.0 <= account_button_y);
                assert!(account_button_y + 42.0 <= height - 58.0 - 12.0);
            }
        }
    }

    #[test]
    fn fixed_account_chips_show_ellipsis_when_identity_is_truncated() {
        assert_eq!(launcher_clip_label("Alex", 16), "Alex");
        assert_eq!(
            launcher_clip_label("VeryLongPlayerIdentity", 8),
            "VeryLong…"
        );
        assert_eq!(launcher_clip_label("Железнодорожник", 6), "Железн…");
        assert_eq!(launcher_clip_label("", 4), "");
    }

    #[test]
    fn home_status_text_uses_width_aware_budget_and_ellipsis() {
        assert_eq!(launcher_home_status_char_limit(300.0), 28);
        assert_eq!(launcher_home_status_char_limit(350.0), 36);
        assert_eq!(launcher_home_status_char_limit(420.0), 46);
        assert_eq!(launcher_home_status_char_limit(560.0), 60);
        let status = "Загрузка игровых ресурсов ".repeat(4);
        let clipped = launcher_clip_label(&status, launcher_home_status_char_limit(300.0));
        assert_eq!(clipped.chars().count(), 29);
        assert!(clipped.ends_with('…'));
    }

    #[test]
    fn account_labels_are_clipped_to_width_aware_character_budgets() {
        assert_eq!(launcher_account_text_limit(320.0), 34);
        assert_eq!(launcher_account_text_limit(390.0), 46);
        assert_eq!(launcher_account_text_limit(568.0), 64);
        assert_eq!(launcher_clip_account_text("Player", 320.0), "Player");
        let clipped = launcher_clip_account_text(&"A".repeat(80), 320.0);
        assert_eq!(clipped.chars().count(), 35);
        assert!(clipped.ends_with('…'));
    }

    #[test]
    fn drawer_account_footer_lines_have_non_overlapping_line_boxes() {
        let line_tops = [16.0_f32, 36.0, 56.0];
        for pair in line_tops.windows(2) {
            assert!(pair[0] + 18.0 <= pair[1]);
        }
        assert!(line_tops[2] + 18.0 <= 92.0);
    }

    #[test]
    fn home_account_chip_lines_fit_inside_both_chip_variants() {
        for compact in [true, false] {
            let (card_y, card_height, name_y, kind_y) =
                launcher_home_account_chip_vertical_layout(compact);
            assert!(name_y >= card_y);
            assert!(name_y + 18.0 <= card_y + card_height);
            if let Some(kind_y) = kind_y {
                assert!(name_y + 18.0 <= kind_y);
                assert!(kind_y + 18.0 <= card_y + card_height);
            }
        }
    }

    #[test]
    fn compact_profile_rows_keep_avatar_name_summary_and_badge_inside_cards() {
        for (height, card_height, avatar_size, badge_height) in [
            (291.0_f32, 48.0_f32, 28.0_f32, 18.0_f32),
            (763.0, 64.0, 36.0, 24.0),
        ] {
            let compact = height < 350.0;
            let row_y = 112.0;
            let (name_y, summary_y) = launcher_profile_row_text_layout(row_y, compact);
            assert!(name_y >= row_y);
            assert!(name_y + 18.0 <= summary_y);
            assert!(summary_y + 18.0 <= row_y + card_height);
            let avatar_y = row_y + (card_height - avatar_size) / 2.0;
            let initial_y = launcher_button_label_y(avatar_y, avatar_size);
            assert!(initial_y >= avatar_y);
            assert!(initial_y + 18.0 <= avatar_y + avatar_size);
            let badge_y = row_y + if compact { 4.0 } else { 12.0 };
            let badge_label_y = launcher_button_label_y(badge_y, badge_height);
            assert!(badge_label_y >= badge_y);
            assert!(badge_label_y + 18.0 <= badge_y + badge_height);
        }
    }

    #[test]
    fn compact_mod_row_title_status_and_detail_fit_inside_card() {
        for (height, row_height) in [(277.25_f32, 48.0_f32), (763.0, 72.0)] {
            let compact = height < 350.0;
            let (title_y, detail_y) = launcher_mod_row_text_layout(140.0, compact);
            assert!(title_y >= 140.0);
            assert!(title_y + 18.0 <= detail_y);
            assert!(detail_y + 18.0 <= 140.0 + row_height);
        }
    }

    #[test]
    fn mods_header_profile_hint_and_first_row_do_not_overlap() {
        for height in [277.25_f32, 291.0, 320.0, 375.0, 763.0] {
            let (card_y, card_height, label_y, hint_y) = launcher_mod_header_layout(height);
            assert!(
                84.0 <= card_y,
                "counter text must finish before the profile strip"
            );
            assert!(label_y >= card_y);
            assert!(label_y + 18.0 <= card_y + card_height);
            assert!(hint_y >= label_y + 18.0);
            assert!(hint_y + 18.0 <= launcher_mod_list_top(height));
            let list_bottom = launcher_mod_list_top(height) + launcher_mod_row_height(height);
            assert!(list_bottom + 8.0 <= launcher_mod_folder_button_y(height));
        }
    }

    #[test]
    fn block_button_label_line_boxes_are_centered_inside_every_button_size() {
        for height in [26.0_f32, 28.0, 30.0, 32.0, 38.0, 42.0, 52.0, 58.0] {
            let top = 100.0;
            let label_top = launcher_button_label_y(top, height);
            assert!(label_top >= top);
            assert!(label_top + 18.0 <= top + height);
            assert!((label_top + 9.0 - (top + height / 2.0)).abs() <= 0.01);
        }
    }

    #[test]
    fn settings_category_tiles_have_distinct_hit_regions_and_ignore_gaps() {
        let left = 20.0;
        let width = 560.0;
        let top = 152.0;
        let tile_width = (width - 36.0) / 2.0;
        let first_left = left + 14.0;
        let second_left = first_left + tile_width + 8.0;

        assert_eq!(
            launcher_settings_category_index(first_left + 2.0, top + 2.0, left, width, top),
            Some(0)
        );
        assert_eq!(
            launcher_settings_category_index(second_left + 2.0, top + 2.0, left, width, top),
            Some(1)
        );
        assert_eq!(
            launcher_settings_category_index(first_left + 2.0, top + 32.0, left, width, top),
            Some(2)
        );
        assert_eq!(
            launcher_settings_category_index(second_left + 2.0, top + 32.0, left, width, top),
            Some(3)
        );
        assert_eq!(
            launcher_settings_category_index(first_left + 2.0, top + 62.0, left, width, top),
            Some(4)
        );
        assert_eq!(
            launcher_settings_category_index(second_left + 2.0, top + 62.0, left, width, top),
            Some(5)
        );
        assert_eq!(
            launcher_settings_category_index(first_left + 2.0, top + 92.0, left, width, top),
            Some(6)
        );
        assert_eq!(
            launcher_settings_category_index(second_left + 2.0, top + 92.0, left, width, top),
            Some(7)
        );
        assert_eq!(
            launcher_settings_category_index(first_left + 2.0, top + 122.0, left, width, top),
            Some(8)
        );
        assert_eq!(
            launcher_settings_category_index(second_left + 2.0, top + 122.0, left, width, top),
            Some(9)
        );
        assert_eq!(
            launcher_settings_category_index(
                first_left + tile_width + 4.0,
                top + 2.0,
                left,
                width,
                top
            ),
            None,
            "the horizontal gap must not activate either tile"
        );
        assert_eq!(
            launcher_settings_category_index(first_left + 2.0, top + 28.0, left, width, top),
            None,
            "the vertical gap must not activate either tile"
        );
        assert_eq!(
            launcher_settings_category_index(left - 1.0, top + 2.0, left, width, top),
            None
        );
    }

    #[test]
    fn compact_mod_rows_fit_above_folder_actions_and_match_hit_regions() {
        for height in [280.0, 291.0, 320.0, 349.0, 350.0, 375.0, 430.0, 844.0] {
            let row_height = launcher_mod_row_height(height);
            let folder_y = launcher_mod_folder_button_y(height);
            let visible = launcher_mod_visible_rows(height);
            if height < 350.0 {
                assert_eq!(row_height, 48.0);
                assert_eq!(visible, 1);
            } else {
                assert_eq!(row_height, 72.0);
            }
            if visible > 0 {
                let last_row_bottom = launcher_mod_list_top(height)
                    + (visible - 1) as f32 * (row_height + 8.0)
                    + row_height;
                assert!(last_row_bottom + 8.0 <= folder_y);
            }
            assert!(
                folder_y + 26.0 <= height - 58.0 - 6.0,
                "mod folder actions must stay above the persistent navigation"
            );
        }
    }

    #[test]
    fn iphone_reference_viewports_keep_launcher_actions_inside_the_screen() {
        // iPhone 12-class HUD coordinates after Minecraft's automatic GUI
        // scale: portrait 1170x2532 -> 390x844; landscape 2532x1170 -> 633x293.
        // iPhone portrait and both landscape orientations are declared in Info.plist.
        for (width, height) in [(390.0_f32, 844.0_f32), (633.0_f32, 293.0_f32)] {
            let content_width = (width - 40.0).clamp(280.0, 560.0);
            let left = (width - content_width) / 2.0;
            assert!(left >= 0.0);
            assert!(left + content_width <= width);

            let (play_y, play_height, builds_y) = launcher_home_button_layout(height);
            assert!(play_y >= 112.0 + launcher_home_profile_card_height(height));
            assert!(play_y + play_height <= builds_y);
            let bottom_limit = height - 70.0;
            if height < 390.0 {
                // Compact landscape moves Builds into the drawer; the Home
                // shortcut is intentionally not rendered in this viewport.
                assert!(builds_y > height);
            } else {
                let builds_bottom = builds_y + launcher_home_builds_height(height);
                assert!(builds_bottom <= bottom_limit);
            }

            let profile_actions_y = launcher_build_actions_y(height);
            assert!(profile_actions_y + 52.0 <= bottom_limit);
            let profile_rows = launcher_profile_visible_rows(height, false);
            let profile_last_bottom = launcher_profile_list_top(height)
                + (profile_rows - 1) as f32 * (launcher_profile_card_height(height) + 8.0)
                + launcher_profile_card_height(height);
            assert!(profile_last_bottom + 8.0 <= profile_actions_y);

            let mod_folder_y = launcher_mod_folder_button_y(height);
            let mod_rows = launcher_mod_visible_rows(height);
            let mod_last_bottom = launcher_mod_list_top(height)
                + (mod_rows - 1) as f32 * (launcher_mod_row_height(height) + 8.0)
                + launcher_mod_row_height(height);
            assert!(mod_last_bottom + 8.0 <= mod_folder_y);
            assert!(mod_folder_y + 26.0 <= height - 58.0 - 6.0);

            let (_, _, _, account_button_y) = launcher_account_layout(height);
            assert!(account_button_y + 42.0 <= bottom_limit);

            let (_, game_button_y, resources_card_y, resources_button_y, card_height) =
                launcher_settings_layout(height);
            assert!(game_button_y + 30.0 <= resources_card_y);
            assert!(resources_button_y + 30.0 <= bottom_limit);
            assert!(card_height >= 68.0);

            let drawer_width = (width * 0.72).clamp(220.0, 280.0).min(width - 48.0);
            assert!(drawer_width >= 220.0);
            let (nav_top, nav_height, nav_gap) = launcher_sidebar_layout(height);
            assert!(nav_top + 5.0 * nav_height + 4.0 * nav_gap <= height - 12.0);

            let (x, y, dialog_width, dialog_height, button_y, button_width) =
                launcher_profile_name_dialog_layout(width, height, content_width);
            assert!(x >= 8.0 && x + dialog_width <= width - 8.0);
            assert!(y >= 0.0 && y + dialog_height <= height);
            assert!(button_y + 32.0 <= y + dialog_height);
            assert!(button_width >= 100.0);
        }
    }

    #[test]
    fn persistent_bottom_navigation_does_not_cover_iphone_page_actions() {
        for height in [277.25_f32, 390.0_f32, 430.0_f32, 763.0_f32] {
            let navigation_top = height - 58.0;
            let (play_y, play_height, builds_y) = launcher_home_button_layout(height);
            assert!(play_y + play_height <= navigation_top - 8.0);
            if height >= 390.0 {
                assert!(builds_y + launcher_home_builds_height(height) <= navigation_top - 12.0);
            }

            assert!(launcher_build_actions_y(height) + 52.0 <= navigation_top - 12.0);
            assert!(launcher_mod_detail_button_y(height) + 42.0 <= navigation_top - 12.0);
            assert!(launcher_mod_folder_button_y(height) + 26.0 <= navigation_top - 6.0);
        }
        assert_eq!(launcher_home_profile_card_height(277.25), 52.0);
        assert_eq!(launcher_home_profile_card_height(390.0), 92.0);
    }

    #[test]
    fn bottom_navigation_labels_fit_the_iphone_portrait_and_landscape_tabs() {
        let atlas = HudAtlas::build(std::path::Path::new(
            "/nonexistent/horizon-navigation-test-assets",
        ))
        .unwrap();
        let labels = ["ГЛАВНАЯ", "СБОРКИ", "МОДЫ", "АККАУНТ", "НАСТР."];
        for width in [390.0_f32, 562.5_f32] {
            let item_width = width / labels.len() as f32;
            for label in labels {
                assert!(
                    launcher_navigation_text_width(&atlas, label) <= item_width - 12.0,
                    "navigation label {label} must fit a {item_width}px iPhone tab"
                );
            }
        }
    }

    #[test]
    fn bottom_navigation_hitboxes_match_the_five_visible_tabs() {
        for (width, height) in [(562.5_f32, 277.25_f32), (390.0_f32, 763.0_f32)] {
            let top = height - 58.0;
            let item_width = width / 5.0;
            for index in 0..5 {
                let center = (index as f32 + 0.5) * item_width;
                assert_eq!(
                    launcher_bottom_nav_index(center, top + 29.0, width, height),
                    Some(index)
                );
                assert_eq!(
                    launcher_page_from_navigation_index(index),
                    [
                        LauncherPage::Home,
                        LauncherPage::Builds,
                        LauncherPage::Mods,
                        LauncherPage::Account,
                        LauncherPage::Settings,
                    ][index]
                );
            }
            assert_eq!(launcher_bottom_nav_index(0.0, top, width, height), Some(0));
            assert_eq!(
                launcher_bottom_nav_index(width, height, width, height),
                Some(4)
            );
            assert_eq!(
                launcher_bottom_nav_index(width / 2.0, top - 0.1, width, height),
                None
            );
            assert_eq!(
                launcher_bottom_nav_index(width / 2.0, height + 0.1, width, height),
                None
            );
            assert_eq!(
                launcher_bottom_nav_index(-0.1, top + 20.0, width, height),
                None
            );
            assert_eq!(
                launcher_bottom_nav_index(width + 0.1, top + 20.0, width, height),
                None
            );
        }
    }

    #[test]
    fn compact_settings_actions_remain_visible_and_have_separate_hit_regions() {
        for height in [280.0, 291.0, 320.0, 349.0, 350.0, 375.0, 430.0, 844.0] {
            let (_, game_button_y, resources_card_y, resources_button_y, card_height) =
                launcher_settings_layout(height);
            assert!(game_button_y + 30.0 <= resources_card_y);
            assert!(resources_button_y + 30.0 <= height - 58.0);
            assert!(resources_button_y >= resources_card_y);
            let resources_height = launcher_settings_resource_card_height(height);
            assert!(resources_button_y + 30.0 <= resources_card_y + resources_height);
            assert!(resources_card_y + resources_height <= height - 58.0);
            assert!(card_height >= 68.0);
        }
    }

    #[test]
    fn iphone_portrait_settings_tiles_hints_and_actions_have_real_clearance() {
        let (game_y, game_button_y, resources_y, resources_button_y, game_height) =
            launcher_settings_layout(763.0);
        let last_tile_bottom = game_y + 48.0 + 4.0 * 30.0 + 26.0;
        assert!(last_tile_bottom + 8.0 <= game_button_y);
        assert!(game_button_y + 28.0 <= game_y + game_height);
        assert!(game_y + game_height + 12.0 <= resources_y);
        let resources_bottom = resources_y + launcher_settings_resource_card_height(763.0);
        let hint_bottom = resources_y + 48.0 + 18.0;
        assert!(hint_bottom + 8.0 <= resources_button_y);
        assert!(resources_button_y + 30.0 <= resources_bottom);
        assert!(resources_bottom <= 763.0 - 58.0);
    }

    #[test]
    fn profile_name_dialog_geometry_keeps_actions_and_input_inside_viewport() {
        for (width, height) in [
            (568.0_f32, 291.0_f32),
            (667.0_f32, 375.0_f32),
            (844.0_f32, 390.0_f32),
            (390.0_f32, 844.0_f32),
        ] {
            let content_width = (width - 40.0).clamp(280.0, 560.0);
            let (x, y, dialog_width, dialog_height, button_y, button_width) =
                launcher_profile_name_dialog_layout(width, height, content_width);
            assert!(x >= 8.0);
            assert!(x + dialog_width <= width - 8.0);
            assert!(y >= 0.0);
            assert!(y + dialog_height <= height);
            assert!(button_y >= y + 100.0);
            assert!(button_y + 32.0 <= y + dialog_height);
            assert!(button_width >= 100.0);
        }
    }

    #[test]
    fn profile_names_reserve_space_for_the_selected_badge() {
        assert_eq!(launcher_profile_name_limit(280.0), 14);
        assert_eq!(launcher_profile_name_limit(359.0), 14);
        assert_eq!(launcher_profile_name_limit(400.0), 18);
        assert_eq!(launcher_profile_name_limit(560.0), 24);
    }

    fn gui(root: &std::path::Path) -> UiResources {
        UiResources {
            atlas: HudAtlas::fonts(root).unwrap(),
            panorama: Arc::new(horizon_client::gfx::panorama::Faces {
                size: 1,
                pixels: [96, 110, 111, 255].repeat(6),
            }),
        }
    }

    fn loading(receiver: Receiver<LoaderMsg>) -> Loading {
        Loading {
            window: None,
            renderer: None,
            gui: None,
            settings: Settings::default(),
            fullscreen: horizon_client::window::FullscreenState::new(false),
            options: None,
            vanilla_root: PathBuf::new(),
            pack_error: None,
            started: Instant::now(),
            panorama_rotation: Default::default(),
            progress: Progress::new(),
            receiver,
            loaded: None,
            handle: None,
            menu_ready: false,
            game_loading_started: false,
            shown: false,
            menu: StartupMenu::default(),
            error: None,
        }
    }

    #[test]
    fn home_progress_indicator_stays_between_profile_card_and_play_action() {
        for height in [280.0, 291.0, 320.0, 375.0] {
            assert!(
                !launcher_home_progress_fits(height),
                "short landscape uses the compact profile card and omits the separate progress row"
            );
        }
        for height in [430.0, 844.0] {
            let (label_y, bar_y) = launcher_home_progress_layout(height);
            let (play_y, _, _) = launcher_home_button_layout(height);
            let card_bottom = 112.0 + launcher_home_profile_card_height(height);
            assert!(launcher_home_progress_fits(height));
            assert!(label_y >= card_bottom + 4.0);
            assert!(bar_y > label_y);
            assert!(bar_y + 5.0 <= play_y);
        }
        assert!(!launcher_home_progress_fits(390.0));
    }

    #[test]
    fn compact_launcher_actions_do_not_overlap_bottom_navigation() {
        for height in [375.0, 390.0, 430.0] {
            let navigation_top = height - 58.0;
            let (play_y, play_height, builds_y) = launcher_home_button_layout(height);
            assert!(play_y >= 204.0);
            assert!(play_y + play_height <= builds_y);
            if height < 390.0 {
                assert!(
                    builds_y > height,
                    "landscape moves build management into the drawer"
                );
            } else {
                assert!(builds_y + launcher_home_builds_height(height) <= navigation_top);
            }
            assert!(
                play_y >= 112.0 + launcher_home_profile_card_height(height),
                "the Play button must not overlap the selected profile card"
            );

            let profile_actions_y = launcher_build_actions_y(height);
            assert!(profile_actions_y + 52.0 <= navigation_top - 12.0);
            for has_status in [false, true] {
                let rows = launcher_profile_visible_rows(height, has_status);
                assert!(rows >= 1);
                let last_row_bottom = 112.0 + (rows - 1) as f32 * 72.0 + 64.0;
                let status_space = if has_status { 24.0 } else { 0.0 };
                assert!(
                    last_row_bottom + 8.0 + status_space <= profile_actions_y,
                    "profile rows and status must stay above action buttons"
                );
            }

            let mod_detail_button_y = launcher_mod_detail_button_y(height);
            assert!(mod_detail_button_y + 42.0 <= navigation_top - 12.0);
            let mod_folder_button_y = launcher_mod_folder_button_y(height);
            let visible_mod_rows = launcher_mod_visible_rows(height);
            assert!(visible_mod_rows >= 1);
            let last_mod_row_bottom =
                launcher_mod_list_top(height) + (visible_mod_rows - 1) as f32 * 80.0 + 72.0;
            assert!(last_mod_row_bottom + 8.0 <= mod_folder_button_y);
            assert!(
                mod_folder_button_y + 26.0 <= navigation_top - 6.0,
                "the mod folder action must stay above bottom navigation"
            );
            assert_eq!(
                launcher_mod_detail_visible_lines(height),
                ((mod_detail_button_y - 24.0 - 142.0).max(0.0) / 18.0).floor() as usize
            );
        }
    }

    #[test]
    fn profile_max_scroll_matches_visible_page_capacity() {
        assert_eq!(launcher_profile_max_scroll(0, 3), 0);
        assert_eq!(launcher_profile_max_scroll(2, 3), 0);
        assert_eq!(launcher_profile_max_scroll(10, 3), 7);
        assert_eq!(launcher_profile_max_scroll(10, 0), 9);
    }

    #[test]
    fn profile_scroll_is_clamped_to_a_complete_visible_page() {
        assert_eq!(launcher_profile_scroll_limit(0, 3, 10), 0);
        assert_eq!(launcher_profile_scroll_limit(2, 3, 1), 0);
        assert_eq!(launcher_profile_scroll_limit(10, 3, 4), 4);
        assert_eq!(launcher_profile_scroll_limit(10, 3, 99), 7);
        assert_eq!(launcher_profile_scroll_limit(10, 0, 99), 9);
    }

    #[test]
    fn profile_editor_character_limits_match_account_and_build_modes() {
        assert_eq!(
            launcher_profile_name_character_limit(ProfileNameMode::OfflineName),
            16
        );
        assert_eq!(
            launcher_profile_name_character_limit(ProfileNameMode::Create),
            48
        );
        assert_eq!(
            launcher_profile_name_character_limit(ProfileNameMode::Rename),
            48
        );
        assert_eq!(
            launcher_profile_name_character_limit(ProfileNameMode::Duplicate),
            48
        );
    }

    #[test]
    fn profile_summary_reports_runtime_version_and_enabled_mod_count() {
        let profile = InstanceProfile {
            schema_version: horizon_client::profiles::PROFILE_SCHEMA_VERSION,
            id: "summary-test".into(),
            name: "Summary".into(),
            minecraft_version: "26.3".into(),
            runtime_id: horizon_client::profiles::CURRENT_RUNTIME_ID.into(),
            mods: vec![
                horizon_client::profiles::ModSelection {
                    project_id: "one".into(),
                    version_id: "1".into(),
                    enabled: true,
                },
                horizon_client::profiles::ModSelection {
                    project_id: "two".into(),
                    version_id: "1".into(),
                    enabled: false,
                },
            ],
            created_at_unix_ms: 0,
        };
        assert_eq!(launcher_profile_summary(&profile, 320.0), "RUST · 1/2 MODS");
        assert_eq!(
            launcher_profile_summary(&profile, 390.0),
            "HORIZON RUST · 1/2 MODS"
        );
        assert_eq!(
            launcher_profile_summary(&profile, 560.0),
            "HORIZON IOS · MC 26.3 · 1/2 MODS"
        );
    }

    #[test]
    fn builds_subtitle_adapts_to_compact_widths() {
        assert_eq!(launcher_builds_subtitle(2, 320.0), "Сборок: 2");
        assert_eq!(launcher_builds_subtitle(2, 390.0), "2 сборок · Rust 26.3");
        assert_eq!(
            launcher_builds_subtitle(2, 568.0),
            "2 профилей запуска · Horizon Rust 26.3"
        );
    }

    #[test]
    fn profile_scrollbar_tracks_scroll_position_and_disappears_when_not_needed() {
        assert_eq!(launcher_profile_scrollbar_layout(844.0, false, 1, 0), None);
        let visible = launcher_profile_visible_rows(844.0, false).max(1);
        let max_scroll = 20usize.saturating_sub(visible);
        let first = launcher_profile_scrollbar_layout(844.0, false, 20, 0).unwrap();
        let last = launcher_profile_scrollbar_layout(844.0, false, 20, max_scroll).unwrap();
        assert!(first.0 < last.0);
        assert_eq!(first.1, last.1);
        assert!(first.1 >= 22.0);
        assert!(last.0 + last.1 <= launcher_build_actions_y(844.0) - 12.0 + 0.01);
    }

    #[test]
    fn build_action_hit_testing_matches_visual_gaps_and_card_bounds() {
        let left = 20.0;
        let gap = 8.0;
        for width in [280.0, 320.0, 560.0] {
            let action_width = (width - gap * 4.0) / 5.0;
            for index in 0..5 {
                let start = left + index as f32 * (action_width + gap);
                assert_eq!(
                    launcher_build_action_index(start + 1.0, left, width),
                    Some(index)
                );
                assert_eq!(
                    launcher_build_action_index(start + action_width - 1.0, left, width),
                    Some(index)
                );
            }
            let first_end = left + action_width;
            assert_eq!(
                launcher_build_action_index(first_end + gap / 2.0, left, width),
                None
            );
            assert_eq!(launcher_build_action_index(left - 1.0, left, width), None);
            assert_eq!(
                launcher_build_action_index(left + width + 1.0, left, width),
                None
            );
        }
    }

    #[test]
    fn profile_row_hit_testing_excludes_gaps_and_respects_scroll_bounds() {
        let height = 400.0;
        assert_eq!(launcher_profile_row_index(112.0, height, 0, 2, 3), Some(0));
        assert_eq!(launcher_profile_row_index(175.9, height, 0, 2, 3), Some(0));
        assert_eq!(launcher_profile_row_index(176.0, height, 0, 2, 3), None);
        assert_eq!(launcher_profile_row_index(183.9, height, 0, 2, 3), None);
        assert_eq!(launcher_profile_row_index(184.0, height, 0, 2, 3), Some(1));
        assert_eq!(launcher_profile_row_index(184.0, height, 1, 2, 3), Some(2));
        assert_eq!(launcher_profile_row_index(256.0, height, 1, 2, 3), None);
        assert_eq!(launcher_profile_row_index(111.9, height, 0, 2, 3), None);

        let compact_height = 291.0;
        let compact_top = launcher_profile_list_top(compact_height);
        let compact_card_height = launcher_profile_card_height(compact_height);
        assert_eq!(compact_top, 98.0);
        assert_eq!(compact_card_height, 48.0);
        assert_eq!(
            launcher_profile_row_index(compact_top + 1.0, compact_height, 0, 1, 1),
            Some(0)
        );
        assert_eq!(
            launcher_profile_row_index(
                compact_top + compact_card_height + 1.0,
                compact_height,
                0,
                1,
                1
            ),
            None
        );
    }

    #[test]
    fn offline_account_title_nickname_and_button_have_separate_lines() {
        for height in [277.25_f32, 291.0, 375.0, 430.0, 499.0, 763.0] {
            let (card_height, name_y, button_y, button_height) =
                launcher_offline_account_layout(height);
            let heading_y = launcher_offline_account_heading_y(height);
            assert!(heading_y + 18.0 <= name_y);
            assert!(name_y + 18.0 <= button_y);
            assert!(button_y + button_height <= 78.0 + card_height);
            let microsoft_top = launcher_account_layout(height).0 - 20.0;
            assert!(78.0 + card_height <= microsoft_top);
        }
    }

    #[test]
    fn offline_account_card_does_not_overlap_microsoft_section() {
        for height in [291.0, 320.0, 375.0, 390.0, 430.0, 667.0, 844.0] {
            let (card_height, _, button_y, button_height) = launcher_offline_account_layout(height);
            let (section_y, _, _, _) = launcher_account_layout(height);
            assert!(78.0 + card_height <= section_y - 20.0);
            assert!(button_y >= 78.0);
            assert!(button_y + button_height <= 78.0 + card_height);
            if height < 430.0 {
                let (_, _, _, account_button_y) = launcher_account_layout(height);
                assert!(account_button_y >= section_y - 20.0);
                assert!(account_button_y + 42.0 <= height - 58.0 - 12.0);
            }
        }
    }

    #[test]
    fn account_actions_stay_above_navigation_on_compact_phones() {
        for height in [
            291.0, 320.0, 349.0, 375.0, 390.0, 420.0, 430.0, 499.0, 500.0,
        ] {
            let (heading_y, description_y, code_y, button_y) = launcher_account_layout(height);
            if height < 430.0 {
                // Compact landscape omits the multi-line instructions and
                // exposes one tappable Microsoft action row.
                let expected_y = if height < 350.0 { 174.0 } else { 188.0 };
                assert_eq!(button_y, expected_y);
                assert!(button_y + 42.0 <= height - 58.0 - 12.0);
            } else {
                assert!(heading_y < description_y && description_y < code_y);
                assert!(button_y >= code_y + 18.0);
                assert!(button_y + 42.0 <= height - 58.0 - 12.0);
            }
        }
    }

    #[test]
    fn compact_landscape_home_separates_profile_and_play_action() {
        for height in [280.0, 297.0, 320.0, 375.0] {
            let (play_y, play_height, builds_y) = launcher_home_button_layout(height);
            let profile_bottom = 112.0 + launcher_home_profile_card_height(height);
            assert!(play_y >= profile_bottom + 8.0);
            assert!(play_y + play_height <= height - 10.0);
            assert!(builds_y > height, "build management moves to the drawer");
        }
    }

    #[test]
    fn tall_launcher_home_keeps_original_play_button_scale() {
        let (play_y, play_height, builds_y) = launcher_home_button_layout(844.0);
        assert_eq!(play_y, 844.0_f32.mul_add(0.52, 0.0).max(230.0));
        assert_eq!(play_height, 58.0);
        assert_eq!(builds_y, play_y + 72.0);
    }

    #[test]
    fn menu_is_usable_while_the_core_worker_is_blocked() {
        let root = std::env::temp_dir().join("horizon-startup-menu-no-world-resources");
        let (sender, receiver) = std::sync::mpsc::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let (published, published_rx) = std::sync::mpsc::channel();
        let worker_root = root.clone();
        let worker = std::thread::spawn(move || {
            sender
                .send(LoaderMsg::Ui(gui(&worker_root), worker_root))
                .unwrap();
            published.send(()).unwrap();
            wait.recv().unwrap();
            sender
                .send(LoaderMsg::Done(Err("core failure".into())))
                .unwrap();
        });
        published_rx.recv().unwrap();
        let mut loading = loading(receiver);
        loading.poll_menu_resources().unwrap();
        assert!(loading.gui.is_some());
        assert!(loading.loaded.is_none());
        assert!(!worker.is_finished());
        // Navigate and enter a world name without a registry, biomes, pack
        // tables or a Game. Replacing fallback artwork preserves this state.
        let title = loading.menu.title.as_mut().unwrap();
        title.mode = horizon_client::title::Mode::Create {
            name: String::new(),
            seed: "42".into(),
            creative: true,
            focus: 0,
            options: Default::default(),
        };
        title.type_text("My world");
        loading.set_ui(gui(&root), root);
        let action = loading.menu.title.as_ref().unwrap().create_action();
        loading.menu.queue_entry(action, "Player".into());
        assert!(
            matches!(&loading.menu.pending, Some(PendingWorldEntry::Local {
            name: Some(name), seed: Some(42), creative: true, create: Some(_), ..
        }) if name == "My world")
        );
        let mut batch = HudBatch::new([1280, 720]);
        loading.draw_menu(&mut batch);
        assert!(
            !batch.vertices.is_empty(),
            "queued entry draws loading progress"
        );
        release.send(()).unwrap();
        worker.join().unwrap();
        loading.poll_menu_resources().unwrap();
        assert!(matches!(loading.loaded, Some(Err(ref error)) if error == "core failure"));
    }

    #[test]
    fn queued_server_keeps_address_and_player_identity() {
        let mut menu = StartupMenu::default();
        menu.queue_entry(
            Action::Connect {
                address: "localhost:25565".into(),
            },
            "Guest".into(),
        );
        assert!(
            matches!(menu.pending.take(), Some(PendingWorldEntry::Server { address, name, .. })
            if address == "localhost:25565" && name == "Guest")
        );
        assert!(menu.pending.take().is_none(), "an entry is consumed once");
    }

    #[test]
    fn launcher_ready_does_not_wait_for_minecraft_resources() {
        let root = std::env::temp_dir().join("horizon-launcher-ready-without-game-data");
        let (sender, receiver) = std::sync::mpsc::channel();
        sender.send(LoaderMsg::Ui(gui(&root), root)).unwrap();
        sender.send(LoaderMsg::MenuReady).unwrap();

        let mut loading = loading(receiver);
        loading.poll_menu_resources().unwrap();

        assert!(
            loading.gui.is_some(),
            "the standalone launcher UI is visible"
        );
        assert!(loading.menu_ready);
        assert!(!loading.game_loading_started);
        assert!(
            loading.loaded.is_none(),
            "Minecraft resources are not loaded"
        );
        assert!(
            loading.handle.is_none(),
            "the lightweight UI worker has exited"
        );
    }

    #[test]
    fn failed_first_run_install_keeps_launcher_open_for_retry() {
        let (sender, receiver) = std::sync::mpsc::channel();
        sender
            .send(LoaderMsg::InstallFailed("network unavailable".into()))
            .unwrap();

        let mut loading = loading(receiver);
        loading.poll_menu_resources().unwrap();

        assert!(loading.menu_ready);
        assert!(!loading.game_loading_started);
        assert!(loading.menu.profiles_open);
        assert_eq!(
            loading.menu.resource_install_status.as_deref(),
            Some("Не удалось загрузить ресурсы: network unavailable")
        );
        assert!(loading.loaded.is_none());
    }

    #[test]
    fn disconnected_core_worker_is_reported_instead_of_waiting_forever() {
        let (sender, receiver) = std::sync::mpsc::channel();
        drop(sender);
        let mut loading = loading(receiver);
        assert_eq!(
            loading.poll_menu_resources().unwrap_err().to_string(),
            "resource loader stopped before finishing"
        );
    }
}
