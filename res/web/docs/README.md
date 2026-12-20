# Backslash

Backslash is a small DSL that compiles to vanilla Minecraft Java Edition 1.20.1 data packs.

> Placeholder documentation for the new docs site. Pages describe the planned structure and exercise the renderer.

## At a glance

```bsl
namespace demo;
use std.exe;

hook tick(period = 1) {
    tellraw(@a, "hello, backslash"); // sends a message every tick
}
```

- [Quickstart](#/pages/1-quickstart) walks through a first build.
- [Language Tour](#/pages/2-language-tour) visits the core primitives.
- [Code Modes](#/pages/3-code-modes) shows what this site can render.

> [!Note]
> Content is intentionally short for now. It will grow as the language and CLI settle.
