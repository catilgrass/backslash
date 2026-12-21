//! Source module graph resolution for read-only editor queries.

use crate::{DocumentGraph, DocumentTarget, SourceFile};
use lang_frontend::modules::{
    ModuleId, ModuleResolution, ModuleSource, ResolvedModule, resolve_modules_with_std,
};
use lang_frontend::{
    ConstDecl, EnumDecl, FnDecl, Path, Program, StructDecl, TraitDecl, lex, parse_module,
};
use std::collections::BTreeMap;

pub struct GraphModules {
    resolution: ModuleResolution,
    by_id: BTreeMap<ModuleId, usize>,
    by_path: BTreeMap<String, usize>,
    method_index: BTreeMap<(ModuleId, String, String), (usize, usize, usize)>,
    trait_method_index: BTreeMap<String, (usize, usize, usize)>,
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
        let mut method_index = BTreeMap::new();
        let mut trait_method_index = BTreeMap::new();
        for (module_index, module) in resolution.modules.iter().enumerate() {
            for (impl_index, implementation) in module.program.impls.iter().enumerate() {
                let Some((definer, type_name)) =
                    resolve_impl_target(module, &implementation.target)
                else {
                    continue;
                };
                for (method_position, method) in implementation.methods.iter().enumerate() {
                    method_index.insert(
                        (definer.clone(), type_name.clone(), method.name.text.clone()),
                        (module_index, impl_index, method_position),
                    );
                }
            }
            for (trait_index, declaration) in module.program.traits.iter().enumerate() {
                for (method_position, method) in declaration.methods.iter().enumerate() {
                    trait_method_index
                        .entry(method.name.text.clone())
                        .or_insert((module_index, trait_index, method_position));
                }
            }
        }
        Self {
            resolution,
            by_id,
            by_path,
            method_index,
            trait_method_index,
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

    pub fn method_declaration(
        &self,
        definer: &ModuleId,
        type_name: &str,
        method: &str,
    ) -> Option<(&ResolvedModule, &FnDecl)> {
        let &(module_index, impl_index, method_index) =
            self.method_index
                .get(&(definer.clone(), type_name.to_owned(), method.to_owned()))?;
        let module = self.resolution.modules.get(module_index)?;
        let implementation = module.program.impls.get(impl_index)?;
        let declaration = implementation.methods.get(method_index)?;
        Some((module, declaration))
    }

    pub fn method_by_name(&self, method: &str) -> Option<(&ResolvedModule, &str, &FnDecl)> {
        let ((_, type_name, _), &(module_index, impl_index, method_index)) = self
            .method_index
            .iter()
            .find(|((_, _, candidate), _)| candidate == method)?;
        let module = self.resolution.modules.get(module_index)?;
        let implementation = module.program.impls.get(impl_index)?;
        let declaration = implementation.methods.get(method_index)?;
        Some((module, type_name.as_str(), declaration))
    }

    pub fn exported_trait(
        &self,
        id: &ModuleId,
        name: &str,
    ) -> Option<(&ResolvedModule, &TraitDecl)> {
        let module = self.module_by_id(id)?;
        if !module.type_exports.contains(name) {
            return None;
        }
        module
            .program
            .traits
            .iter()
            .find(|declaration| declaration.name.text == name)
            .map(|declaration| (module, declaration))
    }

    pub fn imported_trait(
        &self,
        current: &ResolvedModule,
        name: &str,
    ) -> Option<(&ResolvedModule, &TraitDecl)> {
        let target = current.imported_type_names.get(name)?;
        self.exported_trait(target, name)
    }

    pub fn trait_method_declaration(
        &self,
        definer: &ModuleId,
        trait_name: &str,
        method: &str,
    ) -> Option<(&ResolvedModule, &FnDecl)> {
        let (module, declaration) = self.exported_trait(definer, trait_name)?;
        declaration
            .methods
            .iter()
            .find(|candidate| candidate.name.text == method)
            .map(|candidate| (module, candidate))
    }

    pub fn trait_method_by_name(&self, method: &str) -> Option<(&ResolvedModule, &str, &FnDecl)> {
        let &(module_index, trait_index, method_index) = self.trait_method_index.get(method)?;
        let module = self.resolution.modules.get(module_index)?;
        let declaration = module.program.traits.get(trait_index)?;
        let method = declaration.methods.get(method_index)?;
        Some((module, declaration.name.text.as_str(), method))
    }
}

fn resolve_impl_target(module: &ResolvedModule, target: &Path) -> Option<(ModuleId, String)> {
    if target.segments.len() == 1 {
        let name = &target.segments[0].text;
        if module
            .program
            .structs
            .iter()
            .any(|structure| structure.name.text == *name)
            || module
                .program
                .enums
                .iter()
                .any(|enumeration| enumeration.name.text == *name)
        {
            return Some((module.id.clone(), name.clone()));
        }
        let definer = module.imported_type_names.get(name)?;
        return Some((definer.clone(), name.clone()));
    }
    if target.segments.len() == 3 {
        let definer = ModuleId {
            namespace: target.segments[0].text.clone(),
            stem: target.segments[1].text.clone(),
        };
        return Some((definer, target.segments[2].text.clone()));
    }
    None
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
