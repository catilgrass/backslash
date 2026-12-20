## Introduction

`mc-profile` owns the static Minecraft Java Edition target facts used by bsc: accepted version strings, pack manifests, resource layouts, function capabilities, text encodings, NBT/item models, block and sound vocabularies, command roots, hook providers, execution budgets, and verification status. The compiler frontend, backend, analyzer, CLI, and language server read the same profile records.

## Boundaries

`mc-profile` contains no parser, analyzer, emitter, command implementation, or filesystem access. It does not inspect installed Minecraft servers or runtime state. Backend implementations consume these records; adding a Minecraft version means adding and verifying a profile and filling the capabilities that are implemented for it.
