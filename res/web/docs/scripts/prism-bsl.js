(function (Prism) {
  Prism.languages.bsl = {
    comment: {
      pattern: /\/\/[^\r\n]*/,
      greedy: true,
    },
    string: {
      pattern: /"(?:\\[\s\S]|[^\\"\r\n])*"/,
      greedy: true,
    },
    selector: {
      pattern: /@[a-z](?:\[[^\]\r\n]*\])?/,
      greedy: true,
    },
    keyword:
      /\b(?:namespace|use|hook|fn|let|if|else|while|async|spawn|await|return|execute|as|at|in|state|const|pub|self|true|false)\b/,
    type: /\b(?:Int|Void|Bool|Array|Task|Selector|Text|NbtPath|Position|Self)\b/,
    number: /\b\d+(?:\.\d+)?\b/,
    function: /\b[A-Za-z_][A-Za-z0-9_]*(?=\s*\()/,
    property: {
      pattern: /(\.)[A-Za-z_][A-Za-z0-9_]*/,
      lookbehind: true,
    },
    operator: /=>|->|&&|\|\||[+\-*/=!<>]=?/,
    punctuation: /[{}()\[\];,.:?]/,
  };

  Prism.languages.bslir = Prism.languages.bsl;
})(Prism);
