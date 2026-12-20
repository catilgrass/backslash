use crate::{
    AdvancementHook, BackendProfile, BlockVocabulary, BudgetProfile, ChainCounting, CommandProfile,
    FunctionProfile, FunctionResultSemantics, HookProfile, ItemStackModel, LayoutProfile,
    MinedHook, NbtProfile, PackFormat, PackProfile, ProfileId, ProfileStatus, SnbtDialect,
    TextEncoding, TextProfile, VerificationProfile, VocabularyProfile,
};

const PLURAL_LAYOUT: LayoutProfile = LayoutProfile {
    functions: "functions",
    function_tags: "tags/functions",
    advancements: "advancements",
    predicates: "predicates",
    loot_tables: "loot_tables",
    item_modifiers: "item_modifiers",
    recipes: "recipes",
    structures: "structures",
    item_tags: "tags/items",
    block_tags: "tags/blocks",
    entity_type_tags: "tags/entity_types",
    fluid_tags: "tags/fluids",
    game_event_tags: "tags/game_events",
};

const SINGULAR_LAYOUT: LayoutProfile = LayoutProfile {
    functions: "function",
    function_tags: "tags/function",
    advancements: "advancement",
    predicates: "predicate",
    loot_tables: "loot_table",
    item_modifiers: "item_modifier",
    recipes: "recipe",
    structures: "structure",
    item_tags: "tags/item",
    block_tags: "tags/block",
    entity_type_tags: "tags/entity_type",
    fluid_tags: "tags/fluid",
    game_event_tags: "tags/game_event",
};

const fn legacy_pack(
    data: u32,
    resource: u32,
    supported_formats: bool,
    overlays: bool,
) -> PackProfile {
    PackProfile {
        format: PackFormat::Legacy { data, resource },
        supported_formats,
        overlays,
    }
}

const fn versioned_pack(
    data_major: u32,
    data_minor: u32,
    resource_major: u32,
    resource_minor: u32,
) -> PackProfile {
    PackProfile {
        format: PackFormat::Versioned {
            data_major,
            data_minor,
            resource_major,
            resource_minor,
        },
        supported_formats: false,
        overlays: true,
    }
}

const LEGACY_FUNCTIONS: FunctionProfile = FunctionProfile {
    macros: false,
    result_semantics: FunctionResultSemantics::CommandCount,
    return_run: false,
    return_fail: false,
    execute_if_function: false,
};

const MACRO_FUNCTIONS: FunctionProfile = FunctionProfile {
    macros: true,
    result_semantics: FunctionResultSemantics::CommandCount,
    return_run: false,
    return_fail: false,
    execute_if_function: false,
};

const EXPLICIT_FUNCTIONS: FunctionProfile = FunctionProfile {
    macros: true,
    result_semantics: FunctionResultSemantics::ExplicitReturn,
    return_run: true,
    return_fail: true,
    execute_if_function: true,
};

const JSON_TEXT: TextProfile = TextProfile {
    encoding: TextEncoding::Json,
};

const SNBT_TEXT: TextProfile = TextProfile {
    encoding: TextEncoding::Snbt,
};

const LEGACY_NBT: NbtProfile = NbtProfile {
    item_stack: ItemStackModel::CountAndTag,
    snbt: SnbtDialect::Legacy,
    defaulted_item_count: false,
    defaulted_health_air: false,
};

const COMPONENT_NBT: NbtProfile = NbtProfile {
    item_stack: ItemStackModel::DataComponents,
    snbt: SnbtDialect::Legacy,
    defaulted_item_count: true,
    defaulted_health_air: false,
};

const EXTENDED_COMPONENT_NBT: NbtProfile = NbtProfile {
    item_stack: ItemStackModel::DataComponents,
    snbt: SnbtDialect::Extended,
    defaulted_item_count: true,
    defaulted_health_air: true,
};

const COMMAND_BUDGET: BudgetProfile = BudgetProfile {
    chain_limit: 65_536,
    chain_counting: ChainCounting::Commands,
    fork_limit: None,
    function_line_limit: None,
};

const OPERATION_BUDGET: BudgetProfile = BudgetProfile {
    chain_limit: 65_536,
    chain_counting: ChainCounting::Operations,
    fork_limit: Some(65_536),
    function_line_limit: None,
};

const LIMITED_OPERATION_BUDGET: BudgetProfile = BudgetProfile {
    chain_limit: 65_536,
    chain_counting: ChainCounting::Operations,
    fork_limit: Some(65_536),
    function_line_limit: Some(2_000_000),
};

const BASE_SOUND_SOURCES: &[&str] = &[
    "master", "music", "record", "weather", "block", "hostile", "neutral", "player", "ambient",
    "voice",
];

const EXTENDED_SOUND_SOURCES: &[&str] = &[
    "master", "music", "record", "weather", "block", "hostile", "neutral", "player", "ambient",
    "voice", "ui",
];

const KNOWN_1201_VOCABULARY: VocabularyProfile = VocabularyProfile {
    blocks: BlockVocabulary::Builtin1201,
    sound_sources: BASE_SOUND_SOURCES,
};

const PERMISSIVE_VOCABULARY: VocabularyProfile = VocabularyProfile {
    blocks: BlockVocabulary::Permissive,
    sound_sources: BASE_SOUND_SOURCES,
};

const PERMISSIVE_UI_VOCABULARY: VocabularyProfile = VocabularyProfile {
    blocks: BlockVocabulary::Permissive,
    sound_sources: EXTENDED_SOUND_SOURCES,
};

const BASE_COMMAND_ROOTS: &[&str] = &[
    "advancement",
    "attribute",
    "bossbar",
    "clear",
    "clone",
    "damage",
    "data",
    "datapack",
    "defaultgamemode",
    "difficulty",
    "effect",
    "enchant",
    "execute",
    "experience",
    "fill",
    "fillbiome",
    "forceload",
    "function",
    "gamemode",
    "gamerule",
    "give",
    "help",
    "item",
    "kill",
    "list",
    "locate",
    "loot",
    "me",
    "msg",
    "particle",
    "place",
    "playsound",
    "recipe",
    "reload",
    "return",
    "ride",
    "say",
    "schedule",
    "scoreboard",
    "seed",
    "setblock",
    "setworldspawn",
    "spawnpoint",
    "spectate",
    "spreadplayers",
    "stopsound",
    "summon",
    "tag",
    "team",
    "teammsg",
    "teleport",
    "tell",
    "tellraw",
    "time",
    "title",
    "tm",
    "tp",
    "trigger",
    "w",
    "weather",
    "worldborder",
    "xp",
];

const BASE_UNAVAILABLE_ROOTS: &[&str] = &[
    "ban",
    "ban-ip",
    "banlist",
    "debug",
    "deop",
    "jfr",
    "kick",
    "op",
    "pardon",
    "pardon-ip",
    "perf",
    "publish",
    "save-all",
    "save-off",
    "save-on",
    "setidletimeout",
    "stop",
    "whitelist",
];

const BASE_COMMANDS: CommandProfile = CommandProfile {
    exposed_roots: BASE_COMMAND_ROOTS,
    unavailable_roots: BASE_UNAVAILABLE_ROOTS,
};

const EMPTY_COMMANDS: CommandProfile = CommandProfile {
    exposed_roots: &[],
    unavailable_roots: &[],
};

const PAYLOADS_PRIMARY: &[usize] = &[0];
const PAYLOADS_PRIMARY_AND_SECONDARY: &[usize] = &[0, 1];

const LEGACY_ADVANCEMENT_HOOKS: &[AdvancementHook] = &[
    AdvancementHook {
        event: "player.hurt",
        trigger: "minecraft:entity_hurt_player",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.hurt_entity",
        trigger: "minecraft:player_hurt_entity",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.kill_entity",
        trigger: "minecraft:player_killed_entity",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "block.place",
        trigger: "minecraft:placed_block",
        requires_location: true,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "block.interact",
        trigger: "minecraft:item_used_on_block",
        requires_location: true,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "entity.interact",
        trigger: "minecraft:player_interacted_with_entity",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "item.consume",
        trigger: "minecraft:consume_item",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.using_item",
        trigger: "minecraft:using_item",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.tame_entity",
        trigger: "minecraft:tame_animal",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.start_riding",
        trigger: "minecraft:started_riding",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.shot_crossbow",
        trigger: "minecraft:shot_crossbow",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.inventory_changed",
        trigger: "minecraft:inventory_changed",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.changed_dimension",
        trigger: "minecraft:changed_dimension",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.item_damaged",
        trigger: "minecraft:item_durability_changed",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.used_totem",
        trigger: "minecraft:used_totem",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.filled_bucket",
        trigger: "minecraft:filled_bucket",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.effects_changed",
        trigger: "minecraft:effects_changed",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.used_ender_eye",
        trigger: "minecraft:used_ender_eye",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "block.bee_nest_destroyed",
        trigger: "minecraft:bee_nest_destroyed",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.fall_from_height",
        trigger: "minecraft:fall_from_height",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.bred_animals",
        trigger: "minecraft:bred_animals",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.slept_in_bed",
        trigger: "minecraft:slept_in_bed",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.traded_with_villager",
        trigger: "minecraft:villager_trade",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.enchanted_item",
        trigger: "minecraft:enchanted_item",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.brewed_potion",
        trigger: "minecraft:brewed_potion",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.target_hit",
        trigger: "minecraft:target_hit",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY_AND_SECONDARY,
    },
    AdvancementHook {
        event: "player.constructed_beacon",
        trigger: "minecraft:construct_beacon",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.levitation",
        trigger: "minecraft:levitation",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.channeled_lightning",
        trigger: "minecraft:channeled_lightning",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.ride_entity_in_lava",
        trigger: "minecraft:ride_entity_in_lava",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
    AdvancementHook {
        event: "player.lightning_strike",
        trigger: "minecraft:lightning_strike",
        requires_location: false,
        payloads: PAYLOADS_PRIMARY,
    },
];

const LEGACY_MINED_HOOKS: &[MinedHook] = &[
    MinedHook {
        event: "player.mined_stone",
        criterion: "minecraft.stone",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_cobblestone",
        criterion: "minecraft.cobblestone",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_deepslate",
        criterion: "minecraft.deepslate",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_dirt",
        criterion: "minecraft.dirt",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_grass_block",
        criterion: "minecraft.grass_block",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_sand",
        criterion: "minecraft.sand",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_gravel",
        criterion: "minecraft.gravel",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_oak_log",
        criterion: "minecraft.oak_log",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_iron_ore",
        criterion: "minecraft.iron_ore",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_coal_ore",
        criterion: "minecraft.coal_ore",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_copper_ore",
        criterion: "minecraft.copper_ore",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_gold_ore",
        criterion: "minecraft.gold_ore",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_diamond_ore",
        criterion: "minecraft.diamond_ore",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_redstone_ore",
        criterion: "minecraft.redstone_ore",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_emerald_ore",
        criterion: "minecraft.emerald_ore",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_lapis_ore",
        criterion: "minecraft.lapis_ore",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_netherrack",
        criterion: "minecraft.netherrack",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_granite",
        criterion: "minecraft.granite",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_diorite",
        criterion: "minecraft.diorite",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_andesite",
        criterion: "minecraft.andesite",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_tuff",
        criterion: "minecraft.tuff",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_basalt",
        criterion: "minecraft.basalt",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_blackstone",
        criterion: "minecraft.blackstone",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_end_stone",
        criterion: "minecraft.end_stone",
        payloads: PAYLOADS_PRIMARY,
    },
    MinedHook {
        event: "player.mined_obsidian",
        criterion: "minecraft.obsidian",
        payloads: PAYLOADS_PRIMARY,
    },
];

const LEGACY_HOOKS: HookProfile = HookProfile {
    tick: true,
    stat: true,
    before: false,
    advancements: LEGACY_ADVANCEMENT_HOOKS,
    mined: LEGACY_MINED_HOOKS,
};

const EMPTY_HOOKS: HookProfile = HookProfile {
    tick: false,
    stat: false,
    before: false,
    advancements: &[],
    mined: &[],
};

const VERIFICATION_1201: VerificationProfile = VerificationProfile {
    min_java: 17,
    tested_version: Some("1.20.1"),
};

const VERIFICATION_PREVIEW_1203: VerificationProfile = VerificationProfile {
    min_java: 17,
    tested_version: None,
};

const VERIFICATION_PREVIEW_1202: VerificationProfile = VerificationProfile {
    min_java: 17,
    tested_version: None,
};

const VERIFICATION_PREVIEW_1205: VerificationProfile = VerificationProfile {
    min_java: 21,
    tested_version: None,
};

const VERIFICATION_PREVIEW_121: VerificationProfile = VerificationProfile {
    min_java: 21,
    tested_version: None,
};

const VERIFICATION_PLANNED_21: VerificationProfile = VerificationProfile {
    min_java: 21,
    tested_version: None,
};

const VERIFICATION_PLANNED_25: VerificationProfile = VerificationProfile {
    min_java: 25,
    tested_version: None,
};

const VERSIONS_1201: &[&str] = &["1.20.1"];
const VERSIONS_1202: &[&str] = &["1.20.2"];
const VERSIONS_1203: &[&str] = &["1.20.3", "1.20.4"];
const VERSIONS_1205: &[&str] = &["1.20.5", "1.20.6"];
const VERSIONS_121: &[&str] = &["1.21", "1.21.1"];
const VERSIONS_1212: &[&str] = &["1.21.2", "1.21.3"];
const VERSIONS_1214: &[&str] = &["1.21.4"];
const VERSIONS_1215: &[&str] = &["1.21.5"];
const VERSIONS_1216: &[&str] = &["1.21.6"];
const VERSIONS_1217: &[&str] = &["1.21.7", "1.21.8"];
const VERSIONS_1219: &[&str] = &["1.21.9", "1.21.10"];
const VERSIONS_12111: &[&str] = &["1.21.11"];
const VERSIONS_261: &[&str] = &["26.1", "26.1.1", "26.1.2"];
const VERSIONS_262: &[&str] = &["26.2"];
const VERSIONS_263: &[&str] = &["26.3"];
const VERSIONS_264: &[&str] = &["26.4", "26.4.1"];

// The 1.20.2, 1.20.3, 1.20.5, and 1.21 previews reuse the 1.20.1
// advancement, mined-stat, and command data until the corresponding server
// probes verify those capabilities. The 1.21 preview uses singular layout.
pub static PROFILE_TABLE: [BackendProfile; 16] = [
    BackendProfile {
        id: ProfileId::V1_20_1,
        versions: VERSIONS_1201,
        status: ProfileStatus::Verified,
        pack: legacy_pack(15, 15, false, false),
        layout: PLURAL_LAYOUT,
        functions: LEGACY_FUNCTIONS,
        text: JSON_TEXT,
        nbt: LEGACY_NBT,
        vocabulary: KNOWN_1201_VOCABULARY,
        commands: BASE_COMMANDS,
        hooks: LEGACY_HOOKS,
        budget: COMMAND_BUDGET,
        verification: VERIFICATION_1201,
    },
    BackendProfile {
        id: ProfileId::V1_20_2,
        versions: VERSIONS_1202,
        status: ProfileStatus::Preview,
        pack: legacy_pack(18, 18, true, true),
        layout: PLURAL_LAYOUT,
        functions: MACRO_FUNCTIONS,
        text: JSON_TEXT,
        nbt: LEGACY_NBT,
        vocabulary: PERMISSIVE_VOCABULARY,
        commands: BASE_COMMANDS,
        hooks: LEGACY_HOOKS,
        budget: COMMAND_BUDGET,
        verification: VERIFICATION_PREVIEW_1202,
    },
    BackendProfile {
        id: ProfileId::V1_20_3,
        versions: VERSIONS_1203,
        status: ProfileStatus::Preview,
        pack: legacy_pack(26, 22, true, true),
        layout: PLURAL_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: JSON_TEXT,
        nbt: LEGACY_NBT,
        vocabulary: PERMISSIVE_VOCABULARY,
        commands: BASE_COMMANDS,
        hooks: LEGACY_HOOKS,
        budget: OPERATION_BUDGET,
        verification: VERIFICATION_PREVIEW_1203,
    },
    BackendProfile {
        id: ProfileId::V1_20_5,
        versions: VERSIONS_1205,
        status: ProfileStatus::Preview,
        pack: legacy_pack(41, 32, true, true),
        layout: PLURAL_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: JSON_TEXT,
        nbt: COMPONENT_NBT,
        vocabulary: PERMISSIVE_VOCABULARY,
        commands: BASE_COMMANDS,
        hooks: LEGACY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PREVIEW_1205,
    },
    BackendProfile {
        id: ProfileId::V1_21,
        versions: VERSIONS_121,
        status: ProfileStatus::Preview,
        pack: legacy_pack(48, 34, true, true),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: JSON_TEXT,
        nbt: COMPONENT_NBT,
        vocabulary: PERMISSIVE_VOCABULARY,
        commands: BASE_COMMANDS,
        hooks: LEGACY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PREVIEW_121,
    },
    BackendProfile {
        id: ProfileId::V1_21_2,
        versions: VERSIONS_1212,
        status: ProfileStatus::Planned,
        pack: legacy_pack(57, 42, true, true),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: JSON_TEXT,
        nbt: COMPONENT_NBT,
        vocabulary: PERMISSIVE_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_21,
    },
    BackendProfile {
        id: ProfileId::V1_21_4,
        versions: VERSIONS_1214,
        status: ProfileStatus::Planned,
        pack: legacy_pack(61, 46, true, true),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: JSON_TEXT,
        nbt: COMPONENT_NBT,
        vocabulary: PERMISSIVE_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_21,
    },
    BackendProfile {
        id: ProfileId::V1_21_5,
        versions: VERSIONS_1215,
        status: ProfileStatus::Planned,
        pack: legacy_pack(71, 55, true, true),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: SNBT_TEXT,
        nbt: EXTENDED_COMPONENT_NBT,
        vocabulary: PERMISSIVE_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_21,
    },
    BackendProfile {
        id: ProfileId::V1_21_6,
        versions: VERSIONS_1216,
        status: ProfileStatus::Planned,
        pack: legacy_pack(80, 63, true, true),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: SNBT_TEXT,
        nbt: EXTENDED_COMPONENT_NBT,
        vocabulary: PERMISSIVE_UI_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_21,
    },
    BackendProfile {
        id: ProfileId::V1_21_7,
        versions: VERSIONS_1217,
        status: ProfileStatus::Planned,
        pack: legacy_pack(81, 64, true, true),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: SNBT_TEXT,
        nbt: EXTENDED_COMPONENT_NBT,
        vocabulary: PERMISSIVE_UI_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_21,
    },
    BackendProfile {
        id: ProfileId::V1_21_9,
        versions: VERSIONS_1219,
        status: ProfileStatus::Planned,
        pack: versioned_pack(88, 0, 69, 0),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: SNBT_TEXT,
        nbt: EXTENDED_COMPONENT_NBT,
        vocabulary: PERMISSIVE_UI_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_21,
    },
    BackendProfile {
        id: ProfileId::V1_21_11,
        versions: VERSIONS_12111,
        status: ProfileStatus::Planned,
        pack: versioned_pack(94, 1, 75, 0),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: SNBT_TEXT,
        nbt: EXTENDED_COMPONENT_NBT,
        vocabulary: PERMISSIVE_UI_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_21,
    },
    BackendProfile {
        id: ProfileId::V26_1,
        versions: VERSIONS_261,
        status: ProfileStatus::Planned,
        pack: versioned_pack(101, 1, 84, 0),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: SNBT_TEXT,
        nbt: EXTENDED_COMPONENT_NBT,
        vocabulary: PERMISSIVE_UI_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_25,
    },
    BackendProfile {
        id: ProfileId::V26_2,
        versions: VERSIONS_262,
        status: ProfileStatus::Planned,
        pack: versioned_pack(107, 1, 88, 0),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: SNBT_TEXT,
        nbt: EXTENDED_COMPONENT_NBT,
        vocabulary: PERMISSIVE_UI_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_25,
    },
    BackendProfile {
        id: ProfileId::V26_3,
        versions: VERSIONS_263,
        status: ProfileStatus::Planned,
        pack: versioned_pack(121, 0, 97, 1),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: SNBT_TEXT,
        nbt: EXTENDED_COMPONENT_NBT,
        vocabulary: PERMISSIVE_UI_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_25,
    },
    BackendProfile {
        id: ProfileId::V26_4,
        versions: VERSIONS_264,
        status: ProfileStatus::Planned,
        pack: versioned_pack(129, 0, 104, 0),
        layout: SINGULAR_LAYOUT,
        functions: EXPLICIT_FUNCTIONS,
        text: SNBT_TEXT,
        nbt: EXTENDED_COMPONENT_NBT,
        vocabulary: PERMISSIVE_UI_VOCABULARY,
        commands: EMPTY_COMMANDS,
        hooks: EMPTY_HOOKS,
        budget: LIMITED_OPERATION_BUDGET,
        verification: VERIFICATION_PLANNED_25,
    },
];
