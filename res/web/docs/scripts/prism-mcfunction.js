(function (Prism) {
  Prism.languages.mcfunction = {
    comment: {
      pattern: /^\s*#.*/m,
      greedy: true,
    },
    string: {
      pattern: /"(?:\\[\s\S]|[^\\"\r\n])*"|'(?:\\[\s\S]|[^\\'\r\n])*'/,
      greedy: true,
    },
    selector: {
      pattern: /@[a-z](?:\[[^\]\r\n]*\])?/,
      greedy: true,
    },
    number: /\b-?\d+(?:\.\d+)?[bdfLs]?\b/,
    keyword:
      /\b(?:execute|run|if|unless|as|at|positioned|rotated|anchored|align|in|store|result|success|score|entity|block|data|tellraw|say|scoreboard|players|set|add|remove|operation|tag|function|return|summon|give|playsound|particle|effect|advancement|schedule|team|bossbar|title|subtitle|actionbar|time|weather|gamerule|kill|tp|teleport|fill|setblock|setworldspawn|forceload|locate|spreadplayers|xp|experience|enchant|clear|loot|item|recipe|difficulty|defaultgamemode|gamemode|reload|datapack|worldborder|spawnpoint|kick|list|me|msg|tell|trigger|help)\b/,
    operator: /[=~^<>!+*/%-]/,
    punctuation: /[{}()\[\];,.:]/,
  };
})(Prism);
