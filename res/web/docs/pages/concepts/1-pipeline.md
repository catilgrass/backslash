# Compiler Pipeline

Placeholder page for the compiler architecture.

1. `lang-frontend` parses source and resolves compile-time values.
2. `ir` lowers analyzed functions into basic blocks.
3. `lang-backend` emits commands, functions, predicates, tags, and runtime resources.
4. `bsc-analyzer` packages artifacts for the CLI and `bsc-lsp`.

```bsl
namespace pipeline;
fn main() {}
```
