module.exports = grammar({
  name: 'backslash',

  extras: $ => [/\s/, $.line_comment],

  rules: {
    source_file: $ => repeat($._token),

    _token: $ => choice(
      $.block,
      $.paren,
      $.keyword,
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

    keyword: _ => token(prec(1, choice(
      'namespace',
      'use',
      'fn',
      'hook',
      'state',
      'before',
      'pub',
      'await',
      'const',
      'let',
      'if',
      'else',
      'while',
      'return',
      'execute',
      'as',
      'at',
      'in',
      'positioned',
      'self',
      'true',
      'false',
    ))),

    identifier: _ => /[A-Za-z_][A-Za-z0-9_-]*/,

    number: _ => /[0-9]+/,

    string: _ => token(seq('"', repeat(choice(/[^"\\\n\r]/, /\\./)), '"')),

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
