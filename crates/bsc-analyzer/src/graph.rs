//! Source module graph resolution for read-only editor queries.

use crate::{DocumentGraph, DocumentTarget, SourceFile};
use lang_frontend::modules::{
    ModuleId, ModuleResolution, ModuleSource, ResolvedModule, resolve_modules_with_std,
};
use lang_frontend::{ConstDecl, EnumDecl, FnDecl, Program, StructDecl, lex, parse_module};
use std::collections::BTreeMap;

pub struct GraphModules {
    resolution: ModuleResolution,
    by_id: BTreeMap<ModuleId, usize>,
    by_path: BTreeMap<String, usize>,
}

impl GraphModules {
    pub fn resolve(graph: &DocumentGraph, target: DocumentTarget) -> Self {
        let root = module_source(graph.root());
        let includes: Vec<ModuleSource> = graph.includes().iter().map(module_source).collect();
        let resolution = resolve_modules_with_std(target.version(), &root, &includes, true);
        let mut by_id = BTreeMap::new();
        let mut by_path = BTreeMap::new();
        for (index, module) in resolution.modules.iter().enumerate() {
            by_id.insert(module.id.clone(), index);
            by_path.insert(module.path.clone(), index);
        }
        Self {
            resolution,
            by_id,
            by_path,
        }
    }

    pub fn module_by_path(&self, path: &str) -> Option<&ResolvedModule> {
        self.by_path
            .get(path)
            .and_then(|index| self.resolution.modules.get(*index))
    }

    pub fn module_by_id(&self, id: &ModuleId) -> Option<&ResolvedModule> {
        self.by_id
            .get(id)
            .and_then(|index| self.resolution.modules.get(*index))
    }

    pub fn exported_function(
        &self,
        id: &ModuleId,
        name: &str,
    ) -> Option<(&ResolvedModule, &FnDecl)> {
        let module = self.module_by_id(id)?;
        if !module.exports.contains(name) {
            return None;
        }
        module
            .program
            .functions
            .iter()
            .find(|function| function.name.text == name)
            .map(|function| (module, function))
    }

    pub fn exported_constant(
        &self,
        id: &ModuleId,
        name: &str,
    ) -> Option<(&ResolvedModule, &ConstDecl)> {
        let module = self.module_by_id(id)?;
        if !module.exports.contains(name) {
            return None;
        }
        module
            .program
            .constants
            .iter()
            .find(|constant| constant.name.text == name)
            .map(|constant| (module, constant))
    }

    pub fn imported_function(
        &self,
        current: &ResolvedModule,
        name: &str,
    ) -> Option<(&ResolvedModule, &FnDecl)> {
        let target = current.imported_names.get(name)?;
        self.exported_function(target, name)
    }

    pub fn imported_constant(
        &self,
        current: &ResolvedModule,
        name: &str,
    ) -> Option<(&ResolvedModule, &ConstDecl)> {
        let target = current.imported_names.get(name)?;
        self.exported_constant(target, name)
    }

    pub fn exported_enum(&self, id: &ModuleId, name: &str) -> Option<(&ResolvedModule, &EnumDecl)> {
        let module = self.module_by_id(id)?;
        if !module.type_exports.contains(name) {
            return None;
        }
        module
            .program
            .enums
            .iter()
            .find(|enumeration| enumeration.name.text == name)
            .map(|enumeration| (module, enumeration))
    }

    pub fn imported_enum(
        &self,
        current: &ResolvedModule,
        name: &str,
    ) -> Option<(&ResolvedModule, &EnumDecl)> {
        let target = current.imported_type_names.get(name)?;
        self.exported_enum(target, name)
    }

    pub fn exported_struct(
        &self,
        id: &ModuleId,
        name: &str,
    ) -> Option<(&ResolvedModule, &StructDecl)> {
        let module = self.module_by_id(id)?;
        if !module.type_exports.contains(name) {
            return None;
        }
        module
            .program
            .structs
            .iter()
            .find(|structure| structure.name.text == name)
            .map(|structure| (module, structure))
    }

    pub fn imported_struct(
        &self,
        current: &ResolvedModule,
        name: &str,
    ) -> Option<(&ResolvedModule, &StructDecl)> {
        let target = current.imported_type_names.get(name)?;
        self.exported_struct(target, name)
    }
}

fn module_source(file: &SourceFile) -> ModuleSource {
    ModuleSource {
        path: file.path.clone(),
        source: file.source.clone(),
    }
}

pub fn parse_module_source(source: &str, target: DocumentTarget) -> Program {
    let active = crate::document_source_for(source, target);
    let lexed = lex(&active);
    parse_module(&lexed.tokens).program
}
