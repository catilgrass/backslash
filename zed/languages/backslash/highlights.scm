(line_comment) @comment

(string) @string
(nbt_string) @string
(escape_sequence) @string.escape
(selector) @string.special
(number) @number
(builtin_type) @type.builtin
(boolean) @boolean
(self) @variable.builtin

(declaration_keyword) @keyword
(conditional_keyword) @keyword.control
(control_keyword) @keyword.control
(return_keyword) @keyword.return
(async_keyword) @keyword.coroutine
(await_keyword) @keyword.coroutine
(spawn_keyword) @keyword.coroutine
(effect_keyword) @keyword
(operator) @operator
(colon) @operator
(punctuation) @punctuation

"{" @punctuation.bracket
"}" @punctuation.bracket
"[" @punctuation.bracket
"]" @punctuation.bracket
"(" @punctuation.bracket
")" @punctuation.bracket
"::" @punctuation.delimiter

(identifier) @variable

((declaration_keyword) @_fn
  .
  (identifier) @function
  (#eq? @_fn "fn"))

((declaration_keyword) @_hook
  .
  (identifier) @function
  (#eq? @_hook "hook"))

((declaration_keyword) @_namespace
  .
  (identifier) @namespace
  (#eq? @_namespace "namespace"))

((declaration_keyword) @_use
  .
  (identifier) @namespace
  (#eq? @_use "use"))

((declaration_keyword) @_const
  .
  (identifier) @constant
  (#eq? @_const "const"))

((declaration_keyword) @_struct
  .
  (identifier) @type
  (#eq? @_struct "struct"))

((declaration_keyword) @_enum
  .
  (identifier) @type
  (#eq? @_enum "enum"))

((declaration_keyword) @_trait
  .
  (identifier) @type
  (#eq? @_trait "trait"))

((declaration_keyword) @_state
  .
  (identifier) @property
  (#eq? @_state "state"))

((identifier) @function.call
  .
  (paren))

((punctuation) @_dot
  .
  (identifier) @property
  (#eq? @_dot "."))

((identifier) @keyword
  .
  (block)
  (#eq? @keyword "json"))

((identifier) @keyword
  .
  (bracket)
  (#eq? @keyword "json"))

(pair
  key: (string) @property)

(pair
  key: (nbt_string) @property)

(pair
  key: (identifier) @property)
