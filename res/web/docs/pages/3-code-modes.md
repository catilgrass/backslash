# Code Modes

This placeholder page exercises the documentation renderer.

## Highlighted source

```bsl
namespace modes;
use std.exe;

fn main() {
    tellraw(@a, "hi"); // trailing comments appear on hover
}
```

## Diff mode

Add `,diff` to the fence language; leading `-` and `+` mark removed and added lines.

```bsl,diff
namespace modes;
use std.exe;

fn main() {
-     tellraw(@a, "hi");
+     tellraw(@a, "hello");
+     tellraw(@a, "bye");
}
```

```bash,diff
- bsc build src/old.bsl
+ bsc build src/main.bsl
```

## File tree

```file-tree
/Cargo.toml # workspace manifest
/res/web/docs/index.html # docs entry
/res/web/docs/_sidebar.md # generated navigation
/res/web/docs/pages/3-code-modes.md # this page
```

## Terminal demo

```bash,simulation
~# bsc check examples/hello.bsl
examples/hello.bsl: check passed
~# bsc build examples/hello.bsl
Built data pack for `say-some` at dist/say-some
```

## Alerts

> [!Note]
> Notes use the cool blue accent.

> [!Tip]
> Tips use a muted green accent.

> [!Warning]
> Warnings use the warm accent from the brand palette.
