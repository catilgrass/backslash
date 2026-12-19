module.exports = grammar({
  name: 'backslash',

  extras: $ => [/\s/, $.line_comment],

  rules: {
    source_file: $ => repeat($._token),

    _token: $ => choice(
      $.block,
      $.paren,
      $.declaration_keyword,
      $.control_keyword,
      $.return_keyword,
      $.await_keyword,
      $.effect_keyword,
      $.boolean,
      $.self,
      $.selector,
      $.string,
      $.number,
      $.identifier,
      $.operator,
      $.punctuation,
    ),

    block: $ => seq('{', repeat($._token), '}'),

    paren: $ => seq('(', repeat($._token), ')'),

    line_comment: _ => token(seq('//', /.*/)),

    declaration_keyword: _ => token(prec(1, choice(
      'namespace',
      'use',
      'fn',
      'hook',
      'state',
      'before',
      'pub',
      'const',
      'let',
    ))),

    control_keyword: _ => token(prec(1, choice('if', 'else', 'while'))),

    return_keyword: _ => token(prec(1, 'return')),

    await_keyword: _ => token(prec(1, 'await')),

    effect_keyword: _ => token(prec(1, choice(
      'execute',
      'as',
      'at',
      'in',
      'positioned',
    ))),

    boolean: _ => token(prec(1, choice('true', 'false'))),

    self: _ => token(prec(1, 'self')),

    identifier: _ => /[A-Za-z_][A-Za-z0-9_-]*/,

    number: _ => /[0-9]+/,

    string: $ => seq(
      '"',
      repeat(choice($.string_content, $.escape_sequence)),
      '"',
    ),

    string_content: _ => token.immediate(/[^"\\\n\r]+/),

    escape_sequence: _ => token.immediate(/\\(["\\]|.)/),

    selector: _ => /@[aeprs]/,

    operator: _ => choice(
      '->',
      '<=',
      '>=',
      '==',
      '!=',
      '=>',
      '&&',
      '||',
      '+',
      '-',
      '*',
      '/',
      '%',
      '=',
      '<',
      '>',
      ':',
    ),

    punctuation: _ => choice(',', ';', '.'),
  },
});
