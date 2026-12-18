## Introduction

`ir` lowers the analyzed backslash program into basic blocks with explicit effects,
labels, and `await` transitions. It is the shared control-flow representation used
by target backends.

## Boundary

It does not lex or parse source, resolve names, emit target commands, or choose
filesystem paths. Target syntax and resource allocation belong to `lang-backend`.
