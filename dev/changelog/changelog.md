# Changelog

User-visible changes to the bsc compiler and its editor clients.

# 0.2.0 (2026-12-24)

## Bugfix

1. [`crates`] [`bsc`] Use the backend configured in backslash.json. [See details](dev/changelog/details.md#1-crates-bsc-use-the-backend-configured-in-backslashjson)
2. [`crates`] [`lang-frontend`] Reject function-macro line syntax in preview commands. [See details](dev/changelog/details.md#2-crates-lang-frontend-reject-function-macro-line-syntax-in-preview-commands)
3. [`zed`] Keep identifiers that contain keywords intact in Zed highlighting. [See details](dev/changelog/details.md#3-zed-keep-identifiers-that-contain-keywords-intact-in-zed-highlighting)

## Feature

1. **\[BREAKING!\]** [`crates`] [`bsc`] Install the bsc skill at user level by default. [See details](dev/changelog/details.md#1-breaking-crates-bsc-install-the-bsc-skill-at-user-level-by-default)
2. **\[BREAKING!\]** [`crates`] [`bsc`] [`lang-frontend`] [`bsc-analyzer`] Compile source files as modules with exports and per-file imports. [See details](dev/changelog/details.md#2-breaking-crates-bsc-lang-frontend-bsc-analyzer-compile-source-files-as-modules-with-exports-and-per-file-imports)
3. **\[BREAKING!\]** [`crates`] [`ir`] [`bsc-analyzer`] [`bsc`] Emit textual IR as version 3 with compile limits metadata. [See details](dev/changelog/details.md#3-breaking-crates-ir-bsc-analyzer-bsc-emit-textual-ir-as-version-3-with-compile-limits-metadata)
4. **\[BREAKING!\]** [`crates`] [`ir`] [`bsc-analyzer`] [`bsc`] Record the exact backend target in textual IR. [See details](dev/changelog/details.md#4-breaking-crates-ir-bsc-analyzer-bsc-record-the-exact-backend-target-in-textual-ir)
5. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`bsc-analyzer`] [`bsc-lsp`] Add function, method, and trait method overloading with deterministic public names. [See details](dev/changelog/details.md#5-breaking-crates-lang-frontend-ir-bsc-analyzer-bsc-lsp-add-function-method-and-trait-method-overloading-with-deterministic-public-names)
6. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] Replace raw calls with raw blocks and proc injection. [See details](dev/changelog/details.md#6-breaking-crates-lang-frontend-ir-lang-backend-bsc-analyzer-replace-raw-calls-with-raw-blocks-and-proc-injection)
7. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc`] Support cross-namespace calls, linked standard-library sources, and --no-std. [See details](dev/changelog/details.md#7-breaking-crates-lang-frontend-ir-lang-backend-bsc-analyzer-bsc-support-cross-namespace-calls-linked-standard-library-sources-and---no-std)
8. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc-config`] [`bsc`] [`bsc-lsp`] Add explicit async functions, tasks, waits, and cancellation. [See details](dev/changelog/details.md#8-breaking-crates-lang-frontend-ir-lang-backend-bsc-analyzer-bsc-config-bsc-bsc-lsp-add-explicit-async-functions-tasks-waits-and-cancellation)
9. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc-lsp`] Add top-level structs with NBT-backed runtime values. [See details](dev/changelog/details.md#9-breaking-crates-lang-frontend-ir-lang-backend-bsc-analyzer-bsc-lsp-add-top-level-structs-with-nbt-backed-runtime-values)
10. **\[BREAKING!\]** [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc-lsp`] Add unit enums, explicit as casts, and dual-namespace module types. [See details](dev/changelog/details.md#10-breaking-crates-lang-frontend-ir-lang-backend-bsc-analyzer-bsc-lsp-add-unit-enums-explicit-as-casts-and-dual-namespace-module-types)
11. [`crates`] [`bsc`] Select preview Minecraft 1.20.2 through 1.21.1 backends. [See details](dev/changelog/details.md#11-crates-bsc-select-preview-minecraft-1202-through-1211-backends)
12. [`crates`] [`bsc-analyzer`] [`bsc-lsp`] [`vscode`] Analyze project modules in the language server. [See details](dev/changelog/details.md#12-crates-bsc-analyzer-bsc-lsp-vscode-analyze-project-modules-in-the-language-server)
13. [`crates`] [`bsc-analyzer`] [`bsc-lsp`] [`vscode`] Use the workspace target in bsc-lsp. [See details](dev/changelog/details.md#13-crates-bsc-analyzer-bsc-lsp-vscode-use-the-workspace-target-in-bsc-lsp)
14. [`crates`] [`lang-backend`] [`bsc-analyzer`] [`bsc`] Report runtime failures with fixed feedback and cleanup. [See details](dev/changelog/details.md#14-crates-lang-backend-bsc-analyzer-bsc-report-runtime-failures-with-fixed-feedback-and-cleanup)
15. [`crates`] [`lang-frontend`] Add command wrapper modules std.entity, std.team, std.effect, std.particle, std.sound, and std.world. [See details](dev/changelog/details.md#15-crates-lang-frontend-add-command-wrapper-modules-stdentity-stdteam-stdeffect-stdparticle-stdsound-and-stdworld)
16. [`crates`] [`lang-frontend`] Add generated vanilla registry constant modules to the standard library. [See details](dev/changelog/details.md#16-crates-lang-frontend-add-generated-vanilla-registry-constant-modules-to-the-standard-library)
17. [`crates`] [`lang-frontend`] Add std.item, std.predicate, and std.random standard modules. [See details](dev/changelog/details.md#17-crates-lang-frontend-add-stditem-stdpredicate-and-stdrandom-standard-modules)
18. [`crates`] [`lang-frontend`] Add std.math and std.array standard modules. [See details](dev/changelog/details.md#18-crates-lang-frontend-add-stdmath-and-stdarray-standard-modules)
19. [`crates`] [`lang-frontend`] Add std.player command wrappers and entity summon helpers. [See details](dev/changelog/details.md#19-crates-lang-frontend-add-stdplayer-command-wrappers-and-entity-summon-helpers)
20. [`crates`] [`lang-frontend`] Allow strings and JSON as compile-time constants. [See details](dev/changelog/details.md#20-crates-lang-frontend-allow-strings-and-json-as-compile-time-constants)
21. [`crates`] [`lang-frontend`] Conditionally compile source for the selected backend version. [See details](dev/changelog/details.md#21-crates-lang-frontend-conditionally-compile-source-for-the-selected-backend-version)
22. [`crates`] [`lang-frontend`] Extend std.position and std.time and add std.query.exists. [See details](dev/changelog/details.md#22-crates-lang-frontend-extend-stdposition-and-stdtime-and-add-stdqueryexists)
23. [`crates`] [`lang-frontend`] [`bsc-analyzer`] Add generic types, functions, methods, and impl blocks. [See details](dev/changelog/details.md#23-crates-lang-frontend-bsc-analyzer-add-generic-types-functions-methods-and-impl-blocks)
24. [`crates`] [`lang-frontend`] [`bsc-analyzer`] Add the std.position module and canonical Bool declaration. [See details](dev/changelog/details.md#24-crates-lang-frontend-bsc-analyzer-add-the-stdposition-module-and-canonical-bool-declaration)
25. [`crates`] [`lang-frontend`] [`bsc-analyzer`] Evaluate struct and array constants at compile time. [See details](dev/changelog/details.md#25-crates-lang-frontend-bsc-analyzer-evaluate-struct-and-array-constants-at-compile-time)
26. [`crates`] [`lang-frontend`] [`bsc-analyzer`] [`bsc`] Add inherent impl methods and associated functions for structs and enums. [See details](dev/changelog/details.md#26-crates-lang-frontend-bsc-analyzer-bsc-add-inherent-impl-methods-and-associated-functions-for-structs-and-enums)
27. [`crates`] [`lang-frontend`] [`bsc-analyzer`] [`bsc-lsp`] [`vscode`] [`zed`] Add traits, associated types, default methods, and trait bounds. [See details](dev/changelog/details.md#27-crates-lang-frontend-bsc-analyzer-bsc-lsp-vscode-zed-add-traits-associated-types-default-methods-and-trait-bounds)
28. [`crates`] [`lang-frontend`] [`ir`] [`bsc-analyzer`] Add compile-time template functions. [See details](dev/changelog/details.md#28-crates-lang-frontend-ir-bsc-analyzer-add-compile-time-template-functions)
29. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] Add runtime arrays with indexing and non-mutating methods. [See details](dev/changelog/details.md#29-crates-lang-frontend-ir-lang-backend-bsc-analyzer-add-runtime-arrays-with-indexing-and-non-mutating-methods)
30. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] Add runtime Bool locals and compound Bool conditions. [See details](dev/changelog/details.md#30-crates-lang-frontend-ir-lang-backend-bsc-analyzer-add-runtime-bool-locals-and-compound-bool-conditions)
31. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] Support recursive structs through array fields. [See details](dev/changelog/details.md#31-crates-lang-frontend-ir-lang-backend-bsc-analyzer-support-recursive-structs-through-array-fields)
32. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] Unify functions and pass structs and arrays by value. [See details](dev/changelog/details.md#32-crates-lang-frontend-ir-lang-backend-bsc-analyzer-unify-functions-and-pass-structs-and-arrays-by-value)
33. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc-config`] [`bsc`] Add compile-time execute matrices with configurable expansion limits. [See details](dev/changelog/details.md#33-crates-lang-frontend-ir-lang-backend-bsc-analyzer-bsc-config-bsc-add-compile-time-execute-matrices-with-configurable-expansion-limits)
34. [`crates`] [`lang-frontend`] [`ir`] [`lang-backend`] [`bsc-analyzer`] [`bsc-config`] [`bsc`] Allow runtime recursion with a configurable call-depth limit. [See details](dev/changelog/details.md#34-crates-lang-frontend-ir-lang-backend-bsc-analyzer-bsc-config-bsc-allow-runtime-recursion-with-a-configurable-call-depth-limit)
35. [`vscode`] [`zed`] Distinguish JSON and NBT keys from values in editor highlighting. [See details](dev/changelog/details.md#35-vscode-zed-distinguish-json-and-nbt-keys-from-values-in-editor-highlighting)
36. [`vscode`] [`zed`] Highlight target-conditional directives in VS Code and Zed. [See details](dev/changelog/details.md#36-vscode-zed-highlight-target-conditional-directives-in-vs-code-and-zed)

# 0.1.0 (2026-12-20)

0.1.0 is the first release of bsc. It includes the backslash compiler, the `bsc` command-line interface, the `bsc-lsp` language server, and the VS Code and Zed extensions.

## Feature

1. [`crates`] [`bsc`] Compile and check backslash programs from the command line. [See details](dev/changelog/details.md#1-crates-bsc-compile-and-check-backslash-programs-from-the-command-line)
2. [`crates`] [`bsc`] Install the bsc skill in a project. [See details](dev/changelog/details.md#2-crates-bsc-install-the-bsc-skill-in-a-project)
3. [`crates`] [`bsc-analyzer`] Run compiler sessions and document queries. [See details](dev/changelog/details.md#3-crates-bsc-analyzer-run-compiler-sessions-and-document-queries)
4. [`crates`] [`bsc-lsp`] Serve the Backslash Language Server Protocol endpoint. [See details](dev/changelog/details.md#4-crates-bsc-lsp-serve-the-backslash-language-server-protocol-endpoint)
5. [`crates`] [`ir`] Lower programs to control-flow IR and textual `.bslir`. [See details](dev/changelog/details.md#5-crates-ir-lower-programs-to-control-flow-ir-and-textual-bslir)
6. [`crates`] [`lang-backend`] Emit Minecraft Java Edition 1.20.1 data packs. [See details](dev/changelog/details.md#6-crates-lang-backend-emit-minecraft-java-edition-1201-data-packs)
7. [`crates`] [`lang-frontend`] Compile the backslash language. [See details](dev/changelog/details.md#7-crates-lang-frontend-compile-the-backslash-language)
8. [`vscode`] Use bsc from VS Code. [See details](dev/changelog/details.md#8-vscode-use-bsc-from-vs-code)
9. [`zed`] Use bsc from Zed. [See details](dev/changelog/details.md#9-zed-use-bsc-from-zed)
