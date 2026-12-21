#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! Static backend profiles for Minecraft Java Edition targets.

use std::fmt;

mod data;

use data::PROFILE_TABLE;

/// The canonical identifier of a backend profile.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ProfileId {
    /// Minecraft Java Edition 1.20.1.
    V1_20_1,
    /// Minecraft Java Edition 1.20.2.
    V1_20_2,
    /// Minecraft Java Edition 1.20.3 and 1.20.4.
    V1_20_3,
    /// Minecraft Java Edition 1.20.5 and 1.20.6.
    V1_20_5,
    /// Minecraft Java Edition 1.21 and 1.21.1.
    V1_21,
    /// Minecraft Java Edition 1.21.2 and 1.21.3.
    V1_21_2,
    /// Minecraft Java Edition 1.21.4.
    V1_21_4,
    /// Minecraft Java Edition 1.21.5.
    V1_21_5,
    /// Minecraft Java Edition 1.21.6.
    V1_21_6,
    /// Minecraft Java Edition 1.21.7 and 1.21.8.
    V1_21_7,
    /// Minecraft Java Edition 1.21.9 and 1.21.10.
    V1_21_9,
    /// Minecraft Java Edition 1.21.11.
    V1_21_11,
    /// Minecraft Java Edition 26.1, 26.1.1, and 26.1.2.
    V26_1,
    /// Minecraft Java Edition 26.2.
    V26_2,
    /// Minecraft Java Edition 26.3.
    V26_3,
    /// Minecraft Java Edition 26.4 and 26.4.1.
    V26_4,
}

impl ProfileId {
    /// Returns the canonical Minecraft version string for this profile.
    #[must_use]
    pub const fn canonical(self) -> &'static str {
        match self {
            Self::V1_20_1 => "1.20.1",
            Self::V1_20_2 => "1.20.2",
            Self::V1_20_3 => "1.20.3",
            Self::V1_20_5 => "1.20.5",
            Self::V1_21 => "1.21",
            Self::V1_21_2 => "1.21.2",
            Self::V1_21_4 => "1.21.4",
            Self::V1_21_5 => "1.21.5",
            Self::V1_21_6 => "1.21.6",
            Self::V1_21_7 => "1.21.7",
            Self::V1_21_9 => "1.21.9",
            Self::V1_21_11 => "1.21.11",
            Self::V26_1 => "26.1",
            Self::V26_2 => "26.2",
            Self::V26_3 => "26.3",
            Self::V26_4 => "26.4",
        }
    }

    const fn index(self) -> usize {
        self as usize
    }
}

impl Default for ProfileId {
    fn default() -> Self {
        DEFAULT_PROFILE
    }
}

/// The implementation and verification state of a backend profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileStatus {
    /// The profile is described but cannot be selected for compilation yet.
    Planned,
    /// The profile emits output and has static conformance tests, but its
    /// backend has not completed server verification.
    Preview,
    /// The profile emits output and has recorded server verification evidence.
    Verified,
}

impl ProfileStatus {
    /// Returns the lowercase status label used by help and support metadata.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Preview => "preview",
            Self::Verified => "verified",
        }
    }

    /// Returns whether the compiler accepts this status as a target.
    #[must_use]
    pub const fn is_selectable(self) -> bool {
        !matches!(self, Self::Planned)
    }
}

/// The pack-format and manifest family of a backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackFormat {
    /// The legacy integer `pack_format` field through 1.21.8.
    Legacy {
        /// Data-pack format number.
        data: u32,
        /// Resource-pack format number.
        resource: u32,
    },
    /// The `min_format`/`max_format` major.minor form introduced in 1.21.9.
    Versioned {
        /// Data-pack major format.
        data_major: u32,
        /// Data-pack minor format.
        data_minor: u32,
        /// Resource-pack major format.
        resource_major: u32,
        /// Resource-pack minor format.
        resource_minor: u32,
    },
}

/// Manifest capabilities of a backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PackProfile {
    /// Pack and resource formats.
    pub format: PackFormat,
    /// Whether `supported_formats` exists for this format era.
    pub supported_formats: bool,
    /// Whether pack overlays exist for this format era.
    pub overlays: bool,
}

/// Resource directory names below `data/<namespace>` or `data/minecraft`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LayoutProfile {
    /// Function directory.
    pub functions: &'static str,
    /// Function-tag directory.
    pub function_tags: &'static str,
    /// Advancement directory.
    pub advancements: &'static str,
    /// Predicate directory.
    pub predicates: &'static str,
    /// Loot-table directory.
    pub loot_tables: &'static str,
    /// Item-modifier directory.
    pub item_modifiers: &'static str,
    /// Recipe directory.
    pub recipes: &'static str,
    /// Structure directory.
    pub structures: &'static str,
    /// Item-tag directory.
    pub item_tags: &'static str,
    /// Block-tag directory.
    pub block_tags: &'static str,
    /// Entity-type-tag directory.
    pub entity_type_tags: &'static str,
    /// Fluid-tag directory.
    pub fluid_tags: &'static str,
    /// Game-event-tag directory.
    pub game_event_tags: &'static str,
}

/// How a function call result is counted by the game.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FunctionResultSemantics {
    /// The legacy count of commands executed by a function.
    CommandCount,
    /// Explicit function results introduced in 1.20.3.
    ExplicitReturn,
}

/// Function features that affect generation and validation.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FunctionProfile {
    /// Whether function macros exist.
    pub macros: bool,
    /// Function result semantics.
    pub result_semantics: FunctionResultSemantics,
    /// Whether `return run` exists.
    pub return_run: bool,
    /// Whether `return fail` exists.
    pub return_fail: bool,
    /// Whether `execute if function` exists.
    pub execute_if_function: bool,
}

/// The wire encoding of Minecraft text components.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextEncoding {
    /// JSON text components used through 1.21.4.
    Json,
    /// NBT/SNBT text components used from 1.21.5.
    Snbt,
}

/// Text-component facts of a backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TextProfile {
    /// The component encoding.
    pub encoding: TextEncoding,
}

/// The item-stack data model of a backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemStackModel {
    /// The `Count` and `tag` item fields used through 1.20.4.
    CountAndTag,
    /// The `count` and `components` item fields used from 1.20.5.
    DataComponents,
}

/// The SNBT dialect accepted by the backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnbtDialect {
    /// The conservative pre-1.21.5 SNBT form.
    Legacy,
    /// The extended SNBT form introduced in 1.21.5.
    Extended,
}

/// NBT and item-stack facts of a backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NbtProfile {
    /// The item-stack data model.
    pub item_stack: ItemStackModel,
    /// The SNBT dialect.
    pub snbt: SnbtDialect,
    /// Whether a default item count of one may be omitted from stored NBT.
    pub defaulted_item_count: bool,
    /// Whether default Health and Air values may be omitted from stored NBT.
    pub defaulted_health_air: bool,
}

/// How block names and states are validated at compile time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockVocabulary {
    /// Validate against the generated Java Edition 1.20.1 block registry names.
    Builtin1201,
    /// Validate block syntax without an existence or state table.
    Permissive,
}

/// Compile-time vocabulary facts of a backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VocabularyProfile {
    /// Block validation mode.
    pub blocks: BlockVocabulary,
    /// Accepted vanilla sound source categories.
    pub sound_sources: &'static [&'static str],
}

/// Command roots that can be used from generated command wrappers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandProfile {
    /// Command roots exposed as `mc_*` wrappers.
    pub exposed_roots: &'static [&'static str],
    /// Known roots deliberately not exposed to data-pack functions.
    pub unavailable_roots: &'static [&'static str],
}

/// One advancement-backed hook provider.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AdvancementHook {
    /// Canonical backslash hook event name.
    pub event: &'static str,
    /// Minecraft advancement trigger name.
    pub trigger: &'static str,
    /// Whether the trigger needs a location predicate.
    pub requires_location: bool,
    /// Supported payload binding indices.
    pub payloads: &'static [usize],
}

/// One scoreboard-stat-backed hook provider.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MinedHook {
    /// Canonical backslash hook event name.
    pub event: &'static str,
    /// Minecraft statistic criterion after `minecraft.mined:`.
    pub criterion: &'static str,
    /// Supported payload binding indices.
    pub payloads: &'static [usize],
}

/// Hook providers owned by a backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HookProfile {
    /// Whether the tick hook is available.
    pub tick: bool,
    /// Whether the statistic threshold hook is available.
    pub stat: bool,
    /// Whether pre-event interception hooks are available.
    pub before: bool,
    /// Advancement-backed providers.
    pub advancements: &'static [AdvancementHook],
    /// Scoreboard-stat-backed providers.
    pub mined: &'static [MinedHook],
}

impl HookProfile {
    /// Returns the advancement provider for one hook event.
    #[must_use]
    pub fn advancement(&self, event: &str) -> Option<&AdvancementHook> {
        self.advancements.iter().find(|hook| hook.event == event)
    }

    /// Returns the mined-stat provider for one hook event.
    #[must_use]
    pub fn mined(&self, event: &str) -> Option<&MinedHook> {
        self.mined.iter().find(|hook| hook.event == event)
    }
}

/// How command-chain length is counted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChainCounting {
    /// Commands executed in the call chain.
    Commands,
    /// Operations in the call chain, from 1.20.3.
    Operations,
}

/// Execution-budget facts of a backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BudgetProfile {
    /// Default `maxCommandChainLength`.
    pub chain_limit: u32,
    /// Command-chain counting method.
    pub chain_counting: ChainCounting,
    /// Default `maxCommandForkCount`, when the game has the rule.
    pub fork_limit: Option<u32>,
    /// Maximum function length in lines, when the game has the limit.
    pub function_line_limit: Option<u32>,
}

/// Verification and runtime facts of a backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VerificationProfile {
    /// Minimum Java runtime major version for the target family.
    pub min_java: u32,
    /// Representative version with recorded server probe evidence.
    pub tested_version: Option<&'static str>,
}

/// Static facts and implementation status of one backend profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BackendProfile {
    /// Canonical profile identifier.
    pub id: ProfileId,
    /// Accepted exact CLI version strings, canonical version first.
    pub versions: &'static [&'static str],
    /// Implementation and verification state.
    pub status: ProfileStatus,
    /// Pack manifest facts.
    pub pack: PackProfile,
    /// Resource directory names.
    pub layout: LayoutProfile,
    /// Function semantics.
    pub functions: FunctionProfile,
    /// Text-component encoding.
    pub text: TextProfile,
    /// NBT and item-stack facts.
    pub nbt: NbtProfile,
    /// Block and sound vocabulary facts.
    pub vocabulary: VocabularyProfile,
    /// Exposed and unavailable command roots.
    pub commands: CommandProfile,
    /// Hook provider facts.
    pub hooks: HookProfile,
    /// Execution-budget facts.
    pub budget: BudgetProfile,
    /// Verification facts.
    pub verification: VerificationProfile,
}

impl BackendProfile {
    /// Returns whether this profile accepts an exact version string.
    #[must_use]
    pub fn supports_version(&self, version: &str) -> bool {
        self.versions.contains(&version)
    }

    /// Returns whether the compiler accepts this profile as a target.
    #[must_use]
    pub const fn is_selectable(&self) -> bool {
        self.status.is_selectable()
    }
}

/// The default backend profile.
pub const DEFAULT_PROFILE: ProfileId = ProfileId::V1_20_1;

/// A backend version string that could not be selected.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TargetError {
    /// No registered profile accepts the requested version string.
    Unknown(String),
    /// A registered profile exists, but it is still planned.
    Planned(String),
}

impl fmt::Display for TargetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let available = selectable_versions().collect::<Vec<_>>().join(", ");
        match self {
            Self::Unknown(version) => write!(
                formatter,
                "unsupported Minecraft backend `{version}`; available backends: {available}"
            ),
            Self::Planned(version) => write!(
                formatter,
                "unsupported Minecraft backend `{version}` (this target is planned but not implemented yet); available backends: {available}"
            ),
        }
    }
}

impl std::error::Error for TargetError {}

/// Returns the profile record for an identifier.
#[must_use]
pub fn profile(id: ProfileId) -> &'static BackendProfile {
    &PROFILE_TABLE[id.index()]
}

/// Returns all registered profiles in canonical order.
#[must_use]
pub fn profiles() -> &'static [BackendProfile] {
    &PROFILE_TABLE
}

/// Resolves an exact version string to its profile, including planned profiles.
#[must_use]
pub fn lookup(version: &str) -> Option<ProfileId> {
    PROFILE_TABLE
        .iter()
        .find(|profile| profile.supports_version(version))
        .map(|profile| profile.id)
}

/// Returns the registered spelling of an exact version alias.
#[must_use]
pub fn matched_version(version: &str) -> Option<&'static str> {
    PROFILE_TABLE
        .iter()
        .flat_map(|profile| profile.versions.iter().copied())
        .find(|candidate| *candidate == version)
}

/// Resolves an exact version string to a selectable profile.
///
/// # Errors
///
/// Returns [`TargetError::Unknown`] for an unregistered version and
/// [`TargetError::Planned`] for a registered but not yet selectable profile.
pub fn resolve_target(version: &str) -> Result<ProfileId, TargetError> {
    let Some(id) = lookup(version) else {
        return Err(TargetError::Unknown(version.to_owned()));
    };
    if profile(id).is_selectable() {
        Ok(id)
    } else {
        Err(TargetError::Planned(version.to_owned()))
    }
}

/// Returns every accepted version string of the selectable profiles.
pub fn selectable_versions() -> impl Iterator<Item = &'static str> {
    PROFILE_TABLE
        .iter()
        .filter(|profile| profile.is_selectable())
        .flat_map(|profile| profile.versions.iter().copied())
}

#[cfg(test)]
mod tests {
    // WORKAROUND: `assert_is_empty` wants array-literal comparisons for profile
    // slices; `is_empty` keeps the assertions readable. This test module has no
    // library API.
    #![allow(clippy::assert_is_empty)]

    use super::{
        BlockVocabulary, DEFAULT_PROFILE, ItemStackModel, PackFormat, ProfileId, ProfileStatus,
        SnbtDialect, TargetError, TextEncoding, lookup, matched_version, profile, profiles,
        resolve_target, selectable_versions,
    };
    use std::collections::BTreeSet;

    const EXPECTED_IDS: [ProfileId; 16] = [
        ProfileId::V1_20_1,
        ProfileId::V1_20_2,
        ProfileId::V1_20_3,
        ProfileId::V1_20_5,
        ProfileId::V1_21,
        ProfileId::V1_21_2,
        ProfileId::V1_21_4,
        ProfileId::V1_21_5,
        ProfileId::V1_21_6,
        ProfileId::V1_21_7,
        ProfileId::V1_21_9,
        ProfileId::V1_21_11,
        ProfileId::V26_1,
        ProfileId::V26_2,
        ProfileId::V26_3,
        ProfileId::V26_4,
    ];

    #[test]
    fn profile_table_matches_identifiers_and_version_aliases() {
        let table = profiles();
        assert_eq!(table.len(), EXPECTED_IDS.len());
        let mut versions = BTreeSet::new();
        for (entry, expected) in table.iter().zip(EXPECTED_IDS) {
            assert_eq!(entry.id, expected);
            assert_eq!(expected.canonical(), entry.versions[0]);
            assert!(!entry.versions.is_empty());
            for version in entry.versions {
                assert!(versions.insert(*version), "duplicate version {version}");
                assert_eq!(lookup(version), Some(entry.id));
                assert_eq!(matched_version(version), Some(*version));
                assert!(entry.supports_version(version));
            }
        }
    }

    #[test]
    fn selectable_targets_resolve_and_planned_targets_are_rejected() {
        assert_eq!(resolve_target("1.20.1"), Ok(DEFAULT_PROFILE));
        assert_eq!(resolve_target("1.20.2"), Ok(ProfileId::V1_20_2));
        assert_eq!(resolve_target("1.20.4"), Ok(ProfileId::V1_20_3));
        assert_eq!(resolve_target("1.20.5"), Ok(ProfileId::V1_20_5));
        assert_eq!(resolve_target("1.20.6"), Ok(ProfileId::V1_20_5));
        assert_eq!(resolve_target("1.21"), Ok(ProfileId::V1_21));
        assert_eq!(resolve_target("1.21.1"), Ok(ProfileId::V1_21));
        assert_eq!(lookup("1.20.4"), Some(ProfileId::V1_20_3));
        assert_eq!(lookup("1.20.6"), Some(ProfileId::V1_20_5));
        assert_eq!(
            resolve_target("1.21.2"),
            Err(TargetError::Planned("1.21.2".to_owned()))
        );
        assert!(matches!(
            resolve_target("1.20"),
            Err(TargetError::Unknown(_))
        ));
        assert_eq!(matched_version("1.20.4"), Some("1.20.4"));
        assert_eq!(matched_version("1.20"), None);
        assert_eq!(
            selectable_versions().collect::<Vec<_>>(),
            vec![
                "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.20.5", "1.20.6", "1.21", "1.21.1"
            ]
        );
    }

    #[test]
    fn target_errors_name_the_requested_version_and_supported_versions() {
        let planned = resolve_target("1.21.2").expect_err("planned target must be rejected");
        let message = planned.to_string();
        assert!(message.contains("unsupported Minecraft backend `1.21.2`"));
        assert!(message.contains("planned"));
        assert!(message.contains("1.20.1, 1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, 1.21.1"));

        let unknown = resolve_target("1.99").expect_err("unknown target must be rejected");
        assert!(
            unknown
                .to_string()
                .contains("unsupported Minecraft backend `1.99`")
        );
    }

    #[test]
    fn default_profile_keeps_the_1201_baseline() {
        assert_eq!(DEFAULT_PROFILE, ProfileId::V1_20_1);
        assert_eq!(ProfileId::default(), DEFAULT_PROFILE);
        assert_eq!(ProfileStatus::Verified.as_str(), "verified");
        let baseline = profile(DEFAULT_PROFILE);
        assert_eq!(baseline.status, ProfileStatus::Verified);
        assert_eq!(
            baseline.pack.format,
            PackFormat::Legacy {
                data: 15,
                resource: 15
            }
        );
        assert_eq!(baseline.layout.functions, "functions");
        assert_eq!(baseline.layout.function_tags, "tags/functions");
        assert_eq!(baseline.commands.exposed_roots.len(), 62);
        assert_eq!(baseline.commands.unavailable_roots.len(), 18);
        assert!(
            baseline
                .commands
                .exposed_roots
                .windows(2)
                .all(|pair| pair[0] < pair[1])
        );
        assert!(
            baseline
                .commands
                .unavailable_roots
                .windows(2)
                .all(|pair| pair[0] < pair[1])
        );
        assert!(baseline.hooks.tick);
        assert!(baseline.hooks.stat);
        assert!(!baseline.hooks.before);
        assert_eq!(baseline.hooks.advancements.len(), 31);
        assert_eq!(baseline.hooks.mined.len(), 25);
        let target_hit = baseline
            .hooks
            .advancement("player.target_hit")
            .unwrap_or_else(|| panic!("missing player.target_hit provider"));
        assert_eq!(target_hit.payloads, &[0, 1][..]);
        assert_eq!(baseline.text.encoding, TextEncoding::Json);
        assert_eq!(baseline.verification.tested_version, Some("1.20.1"));
    }

    #[test]
    fn preview_profile_covers_1203_and_1204_layout_and_semantics() {
        let preview = profile(ProfileId::V1_20_3);
        assert_eq!(preview.status, ProfileStatus::Preview);
        assert_eq!(preview.versions, &["1.20.3", "1.20.4"]);
        assert_eq!(
            preview.pack.format,
            PackFormat::Legacy {
                data: 26,
                resource: 22
            }
        );
        assert_eq!(preview.layout.functions, "functions");
        assert_eq!(preview.layout.function_tags, "tags/functions");
        assert!(preview.functions.macros);
        assert!(preview.functions.return_run);
        assert!(preview.functions.return_fail);
        assert!(preview.functions.execute_if_function);
        assert_eq!(preview.text.encoding, TextEncoding::Json);
        assert_eq!(preview.vocabulary.blocks, BlockVocabulary::Permissive);
        assert_eq!(
            preview.commands.exposed_roots,
            profile(DEFAULT_PROFILE).commands.exposed_roots
        );
        assert_eq!(preview.hooks.advancements.len(), 31);
        assert_eq!(preview.hooks.mined.len(), 25);
        assert_eq!(preview.budget.fork_limit, Some(65_536));
    }

    #[test]
    fn preview_profile_covers_1205_and_1206_boundaries() {
        let preview = profile(ProfileId::V1_20_5);
        assert_eq!(preview.status, ProfileStatus::Preview);
        assert_eq!(preview.versions, &["1.20.5", "1.20.6"]);
        assert_eq!(
            preview.pack.format,
            PackFormat::Legacy {
                data: 41,
                resource: 32
            }
        );
        assert_eq!(preview.layout.functions, "functions");
        assert_eq!(preview.layout.advancements, "advancements");
        assert!(preview.functions.macros);
        assert_eq!(preview.text.encoding, TextEncoding::Json);
        assert_eq!(preview.nbt.item_stack, ItemStackModel::DataComponents);
        assert_eq!(preview.nbt.snbt, SnbtDialect::Legacy);
        assert!(preview.nbt.defaulted_item_count);
        assert!(!preview.nbt.defaulted_health_air);
        assert_eq!(preview.vocabulary.blocks, BlockVocabulary::Permissive);
        assert_eq!(
            preview.commands.exposed_roots,
            profile(DEFAULT_PROFILE).commands.exposed_roots
        );
        assert_eq!(preview.hooks.advancements.len(), 31);
        assert_eq!(preview.hooks.mined.len(), 25);
        assert_eq!(preview.verification.min_java, 21);
        assert_eq!(preview.verification.tested_version, None);
    }

    #[test]
    fn preview_profile_covers_121_and_1211_singular_boundaries() {
        let preview = profile(ProfileId::V1_21);
        assert_eq!(preview.status, ProfileStatus::Preview);
        assert_eq!(preview.versions, &["1.21", "1.21.1"]);
        assert_eq!(
            preview.pack.format,
            PackFormat::Legacy {
                data: 48,
                resource: 34
            }
        );
        assert_eq!(preview.layout.functions, "function");
        assert_eq!(preview.layout.function_tags, "tags/function");
        assert_eq!(preview.layout.advancements, "advancement");
        assert_eq!(preview.layout.predicates, "predicate");
        assert!(preview.functions.macros);
        assert_eq!(preview.text.encoding, TextEncoding::Json);
        assert_eq!(preview.nbt.item_stack, ItemStackModel::DataComponents);
        assert_eq!(preview.vocabulary.blocks, BlockVocabulary::Permissive);
        assert_eq!(
            preview.commands.exposed_roots,
            profile(DEFAULT_PROFILE).commands.exposed_roots
        );
        assert_eq!(
            preview.commands.unavailable_roots,
            profile(DEFAULT_PROFILE).commands.unavailable_roots
        );
        assert_eq!(preview.hooks.advancements.len(), 31);
        assert_eq!(preview.hooks.mined.len(), 25);
        assert_eq!(preview.verification.min_java, 21);
        assert_eq!(preview.verification.tested_version, None);
    }

    #[test]
    fn future_profiles_track_major_generator_boundaries() {
        let v1202 = profile(ProfileId::V1_20_2);
        assert_eq!(v1202.status, ProfileStatus::Preview);
        assert_eq!(
            v1202.pack.format,
            PackFormat::Legacy {
                data: 18,
                resource: 18
            }
        );
        assert!(v1202.functions.macros);
        assert!(!v1202.functions.return_run);
        assert_eq!(v1202.text.encoding, TextEncoding::Json);
        assert_eq!(
            v1202.commands.exposed_roots,
            profile(DEFAULT_PROFILE).commands.exposed_roots
        );
        assert_eq!(
            v1202.commands.unavailable_roots,
            profile(DEFAULT_PROFILE).commands.unavailable_roots
        );
        assert_eq!(v1202.hooks.advancements.len(), 31);
        assert_eq!(v1202.hooks.mined.len(), 25);

        let v121 = profile(ProfileId::V1_21);
        assert_eq!(v121.layout.functions, "function");
        assert_eq!(v121.layout.advancements, "advancement");
        assert_eq!(v121.layout.function_tags, "tags/function");
        assert_eq!(v121.text.encoding, TextEncoding::Json);
        assert_eq!(v121.nbt.snbt, SnbtDialect::Legacy);

        let v1215 = profile(ProfileId::V1_21_5);
        assert_eq!(
            v1215.pack.format,
            PackFormat::Legacy {
                data: 71,
                resource: 55
            }
        );
        assert_eq!(v1215.text.encoding, TextEncoding::Snbt);
        assert_eq!(v1215.nbt.snbt, SnbtDialect::Extended);
        assert!(v1215.nbt.defaulted_item_count);
        assert!(v1215.nbt.defaulted_health_air);

        assert!(
            !profile(ProfileId::V1_21_5)
                .vocabulary
                .sound_sources
                .contains(&"ui")
        );
        assert!(
            profile(ProfileId::V1_21_6)
                .vocabulary
                .sound_sources
                .contains(&"ui")
        );
        assert_eq!(
            profile(ProfileId::V1_21_6).pack.format,
            PackFormat::Legacy {
                data: 80,
                resource: 63
            }
        );
        assert_eq!(
            profile(ProfileId::V1_21_7).pack.format,
            PackFormat::Legacy {
                data: 81,
                resource: 64
            }
        );
        assert_eq!(lookup("1.21.8"), Some(ProfileId::V1_21_7));

        let v1219 = profile(ProfileId::V1_21_9);
        assert_eq!(
            v1219.pack.format,
            PackFormat::Versioned {
                data_major: 88,
                data_minor: 0,
                resource_major: 69,
                resource_minor: 0
            }
        );
        assert!(!v1219.pack.supported_formats);
        assert!(v1219.pack.overlays);

        let v261 = profile(ProfileId::V26_1);
        assert_eq!(
            v261.pack.format,
            PackFormat::Versioned {
                data_major: 101,
                data_minor: 1,
                resource_major: 84,
                resource_minor: 0
            }
        );
        assert_eq!(v261.verification.min_java, 25);
        assert_eq!(lookup("26.1.2"), Some(ProfileId::V26_1));
        assert_eq!(
            profile(ProfileId::V26_4).pack.format,
            PackFormat::Versioned {
                data_major: 129,
                data_minor: 0,
                resource_major: 104,
                resource_minor: 0
            }
        );
    }

    #[test]
    fn profile_tables_obey_status_and_capability_invariants() {
        for entry in profiles() {
            assert!(!entry.versions.is_empty());
            assert!(entry.verification.min_java >= 17);
            assert_eq!(
                entry.verification.tested_version.is_some(),
                entry.status == ProfileStatus::Verified
            );
            let mut events = BTreeSet::new();
            for hook in entry.hooks.advancements {
                assert!(events.insert(hook.event), "duplicate hook {}", hook.event);
                assert!(hook.trigger.starts_with("minecraft:"));
            }
            for hook in entry.hooks.mined {
                assert!(events.insert(hook.event), "duplicate hook {}", hook.event);
                assert!(hook.criterion.starts_with("minecraft."));
            }
            if entry.is_selectable() {
                assert!(!entry.commands.exposed_roots.is_empty());
                assert!(!entry.commands.unavailable_roots.is_empty());
                assert!(entry.hooks.tick);
                assert_eq!(entry.text.encoding, TextEncoding::Json);
            } else {
                assert!(entry.commands.exposed_roots.is_empty());
                assert!(entry.commands.unavailable_roots.is_empty());
                assert!(entry.hooks.advancements.is_empty());
                assert!(entry.hooks.mined.is_empty());
            }
            assert!(
                entry
                    .commands
                    .exposed_roots
                    .iter()
                    .all(|root| !entry.commands.unavailable_roots.contains(root))
            );
        }
    }
}
