# Quickstart

> [!Note]
> Placeholder walkthrough. Commands and output are illustrative.

## 1. Write a source file

```bsl
namespace hello;
use std.exe;

fn main() {
    tellraw(@a, "hi"); // first message
    tellraw(@a, "bye"); // second message
}
```

## 2. Build a pack

```bash,simulation
~# bsc build hello.bsl
Built data pack for `hello` at dist/hello
~# ls dist/hello
data  pack.mcmeta
```

The result is an ordinary data pack:

```file-tree
/dist/hello/pack.mcmeta # pack metadata
/dist/hello/data/minecraft/tags/functions/load.json # load tag
/dist/hello/data/hello/functions/main.mcfunction # compiled program
/dist/hello/data/hello/functions/__bs/runtime.mcfunction # small runtime layer
```

> [!Tip]
> Run `bsc check hello.bsl` while editing to catch diagnostics before a build.

## Next steps

Continue with the [Language Tour](#/pages/2-language-tour).
