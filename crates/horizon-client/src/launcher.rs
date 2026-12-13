//! Mobile launcher state and runtime catalogue.
//!
//! The launcher is a Rust-owned UI model. Rendering is intentionally kept on the
//! existing wgpu/winit graphics path: no WebView, browser UI, or second GPU
//! context is introduced. The model is independent of rendering so layout,
//! navigation and motion can be tested without an iOS device.

use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeAvailability {
    /// Runtime is compiled into this app and can be started by the current entry point.
    Bundled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimeDescriptor {
    /// Stable internal identifier; do not use the display label as a storage key.
    pub id: &'static str,
    pub display_name: &'static str,
    pub minecraft_version: &'static str,
    pub availability: RuntimeAvailability,
}

pub const CURRENT_RUNTIME: RuntimeDescriptor = RuntimeDescriptor {
    id: "minecraft-java-26.3",
    display_name: "Minecraft Java 26.3",
    minecraft_version: "26.3",
    availability: RuntimeAvailability::Bundled,
};

/// Versions that this particular app build can actually launch.
pub const fn available_runtimes() -> &'static [RuntimeDescriptor] {
    &[CURRENT_RUNTIME]
}

/// Primary destinations in the mobile launcher.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LauncherTab {
    #[default]
    Home,
    Versions,
    Mods,
    Accounts,
    Settings,
}

impl LauncherTab {
    pub const ALL: [Self; 5] = [
        Self::Home,
        Self::Versions,
        Self::Mods,
        Self::Accounts,
        Self::Settings,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Home => "Главная",
            Self::Versions => "Версии",
            Self::Mods => "Моды",
            Self::Accounts => "Аккаунты",
            Self::Settings => "Настройки",
        }
    }
}

/// The mods destination is visible from day one, but deliberately non-interactive
/// until a real mobile-compatible catalogue and install pipeline exist.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModsPageState {
    #[default]
    Planned,
}

impl ModsPageState {
    pub const fn title(self) -> &'static str {
        "Моды"
    }

    pub const fn message(self) -> &'static str {
        "Каталог модов появится в будущих обновлениях. Здесь можно будет выбирать моды и собирать собственную конфигурацию."
    }

    pub const fn is_install_enabled(self) -> bool {
        false
    }
}

/// Navigation state shared by the launcher renderer and input handling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LauncherState {
    pub tab: LauncherTab,
    pub previous_tab: LauncherTab,
}

impl LauncherState {
    pub fn select(&mut self, tab: LauncherTab) {
        if self.tab != tab {
            self.previous_tab = self.tab;
            self.tab = tab;
        }
    }

    pub fn is_mods_page(&self) -> bool {
        self.tab == LauncherTab::Mods
    }
}

/// Responsive layout classes. Values are based on logical points, not pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutClass {
    Compact,
    Regular,
    Wide,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LauncherLayout {
    pub class: LayoutClass,
    pub content_max_width: f32,
    pub horizontal_padding: f32,
    pub bottom_bar_height: f32,
    pub use_rail: bool,
}

impl LauncherLayout {
    pub fn for_viewport(width: f32, height: f32) -> Self {
        let short_side = width.min(height);
        if short_side < 430.0 {
            Self {
                class: LayoutClass::Compact,
                content_max_width: 560.0,
                horizontal_padding: 20.0,
                bottom_bar_height: 76.0,
                use_rail: false,
            }
        } else if width < 900.0 {
            Self {
                class: LayoutClass::Regular,
                content_max_width: 760.0,
                horizontal_padding: 28.0,
                bottom_bar_height: 82.0,
                use_rail: false,
            }
        } else {
            Self {
                class: LayoutClass::Wide,
                content_max_width: 1120.0,
                horizontal_padding: 36.0,
                bottom_bar_height: 0.0,
                use_rail: true,
            }
        }
    }
}

/// Time-based transition for tab changes and card entrances.
///
/// Call `sample` with elapsed time from the transition start. Rendering remains
/// deterministic and independent of the display refresh rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    duration: Duration,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            duration: Duration::from_millis(260),
        }
    }
}

impl Motion {
    pub const fn new(duration: Duration) -> Self {
        Self { duration }
    }

    /// Cubic ease-out in [0, 1].
    pub fn sample(self, elapsed: Duration) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        let t = (elapsed.as_secs_f32() / self.duration.as_secs_f32()).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    pub fn is_finished(self, elapsed: Duration) -> bool {
        elapsed >= self.duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_ios_runtime_is_listed_as_bundled() {
        let runtimes = available_runtimes();
        assert_eq!(runtimes.len(), 1);
        assert_eq!(runtimes[0].id, "minecraft-java-26.3");
        assert_eq!(runtimes[0].minecraft_version, "26.3");
        assert_eq!(runtimes[0].availability, RuntimeAvailability::Bundled);
    }

    #[test]
    fn runtime_ids_are_nonempty_and_unique() {
        let runtimes = available_runtimes();
        for (index, runtime) in runtimes.iter().enumerate() {
            assert!(!runtime.id.is_empty());
            assert!(runtimes[..index].iter().all(|other| other.id != runtime.id));
        }
    }

    #[test]
    fn launcher_navigation_remembers_previous_tab() {
        let mut state = LauncherState::default();
        state.select(LauncherTab::Mods);
        assert_eq!(state.tab, LauncherTab::Mods);
        assert_eq!(state.previous_tab, LauncherTab::Home);
        assert!(state.is_mods_page());
    }

    #[test]
    fn mods_are_visible_but_cannot_be_installed_yet() {
        assert_eq!(LauncherTab::ALL[2], LauncherTab::Mods);
        assert!(!ModsPageState::Planned.is_install_enabled());
        assert!(ModsPageState::Planned.message().contains("будущих обновлениях"));
    }

    #[test]
    fn responsive_layout_uses_bottom_navigation_on_phone() {
        let layout = LauncherLayout::for_viewport(390.0, 844.0);
        assert_eq!(layout.class, LayoutClass::Compact);
        assert!(!layout.use_rail);
        assert!(layout.bottom_bar_height > 0.0);
    }

    #[test]
    fn responsive_layout_uses_navigation_rail_on_wide_viewports() {
        let layout = LauncherLayout::for_viewport(1024.0, 768.0);
        assert_eq!(layout.class, LayoutClass::Wide);
        assert!(layout.use_rail);
        assert_eq!(layout.bottom_bar_height, 0.0);
    }

    #[test]
    fn regular_layout_keeps_bottom_navigation() {
        let layout = LauncherLayout::for_viewport(600.0, 900.0);
        assert_eq!(layout.class, LayoutClass::Regular);
        assert!(!layout.use_rail);
        assert!(layout.bottom_bar_height > 0.0);
    }

    #[test]
    fn motion_is_monotonic_and_finishes_at_one() {
        let motion = Motion::default();
        let start = motion.sample(Duration::ZERO);
        let middle = motion.sample(Duration::from_millis(130));
        let end = motion.sample(Duration::from_millis(260));
        assert_eq!(start, 0.0);
        assert!(middle > start && middle < end);
        assert_eq!(end, 1.0);
        assert!(motion.is_finished(Duration::from_millis(260)));
    }
}
