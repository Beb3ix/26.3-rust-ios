//! Launcher-facing runtime catalogue.
//!
//! This is deliberately metadata only: listing a version does not claim that a
//! compatible game runtime is installed or downloadable. The iOS app currently
//! ships exactly one runtime, the client built into this application.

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
///
/// Keep unsupported versions out of this list. Future downloadable or separately
/// compiled runtimes must be added only alongside their preparation and launch paths.
pub const fn available_runtimes() -> &'static [RuntimeDescriptor] {
    &[CURRENT_RUNTIME]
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
}
