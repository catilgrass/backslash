module.exports = grammar({
    name: "backslash",

    extras: ($) => [/\s/, $.line_comment],

    rules: {
        source_file: ($) => repeat($._token),

        _token: ($) => choice($.colon, $._block_token),

        // Braces also introduce JSON objects and NBT compounds. A `key: value`
        // entry is parsed as a pair so highlighting can tell keys from values
        // without treating function parameter annotations as keys.
        _block_token: ($) =>
            choice(
                $.conditional_keyword,
                $.block,
                $.bracket,
                $.paren,
                $.declaration_keyword,
                $.control_keyword,
                $.return_keyword,
                $.async_keyword,
                $.await_keyword,
                $.spawn_keyword,
                $.effect_keyword,
                $.builtin_type,
                $.boolean,
                $.self,
                $.selector,
                $.string,
                $.nbt_string,
                $.number,
                $.identifier,
                $.operator,
                $.punctuation,
            ),

        block: ($) => seq("{", repeat(choice($.pair, $._block_token)), "}"),

        bracket: ($) => seq("[", repeat($._token), "]"),

        paren: ($) => seq("(", repeat($._token), ")"),

        pair: ($) =>
            seq(
                field("key", $._pair_key),
                $.colon,
                field("value", $._pair_value),
            ),

        _pair_key: ($) => choice($.string, $.nbt_string, $.identifier),

        _pair_value: ($) =>
            choice(
                $.block,
                $.bracket,
                $.paren,
                $.string,
                $.nbt_string,
                $.number,
                $.builtin_type,
                $.boolean,
                $.self,
                $.selector,
                $.identifier,
                $.operator,
            ),

        line_comment: (_) => token(seq("//", /.*/)),

        conditional_keyword: (_) => token(/#(?:if|elif|else|endif)/),

        declaration_keyword: (_) =>
            token(
                choice(
                    "namespace",
                    "use",
                    "fn",
                    "enum",
                    "struct",
                    "trait",
                    "for",
                    "impl",
                    "hook",
                    "state",
                    "before",
                    "pub",
                    "const",
                    "let",
                    "raw",
                    "proc",
                ),
            ),

        control_keyword: (_) => token(choice("if", "else", "while")),

        return_keyword: (_) => token("return"),

        async_keyword: (_) => token("async"),

        await_keyword: (_) => token("await"),

        spawn_keyword: (_) => token("spawn"),

        effect_keyword: (_) =>
            token(choice("execute", "as", "at", "in", "positioned")),

        builtin_type: (_) =>
            token(
                choice(
                    "Int",
                    "Bool",
                    "Void",
                    "Array",
                    "Selector",
                    "Text",
                    "NbtPath",
                    "Position",
                    "Self",
                    "Task",
                ),
            ),

        boolean: (_) => token(choice("true", "false")),

        self: (_) => token("self"),

        identifier: (_) => /[A-Za-z_][A-Za-z0-9_-]*/,

        number: (_) => /[0-9]+(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?[bBsSlLfFdD]?/,

        string: ($) =>
            seq('"', repeat(choice($.string_content, $.escape_sequence)), '"'),

        string_content: (_) => token.immediate(/[^"\\\n\r]+/),

        nbt_string: ($) =>
            seq(
                "'",
                repeat(choice($.nbt_string_content, $.escape_sequence)),
                "'",
            ),

        nbt_string_content: (_) => token.immediate(/[^'\\\n\r]+/),

        escape_sequence: (_) => token.immediate(/\\(["\\]|.)/),

        selector: (_) => /@[aeprs]/,

        operator: (_) =>
            choice(
                "->",
                "<=",
                ">=",
                "==",
                "!=",
                "!",
                "=>",
                "&&",
                "||",
                "+",
                "-",
                "*",
                "/",
                "%",
                "=",
                "<",
                ">",
            ),

        colon: (_) => ":",

        punctuation: (_) => choice(",", ";", ".", "::"),
    },
});
