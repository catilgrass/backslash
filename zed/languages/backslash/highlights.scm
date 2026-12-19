(line_comment) @comment

(string) @string
(string_content) @string
(escape_sequence) @string.escape
(selector) @string.special
(number) @number
(boolean) @boolean
(self) @variable.builtin

(declaration_keyword) @keyword
(control_keyword) @keyword.control
(return_keyword) @keyword.return
(await_keyword) @keyword.coroutine
(effect_keyword) @keyword
(operator) @operator
(punctuation) @punctuation

"{" @punctuation.bracket
"}" @punctuation.bracket
"(" @punctuation.bracket
")" @punctuation.bracket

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
