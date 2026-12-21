//! Source module graph resolution for read-only editor queries.

use crate::{DocumentGraph, DocumentTarget, SourceFile};
use lang_frontend::modules::{
    ModuleId, ModuleResolution, ModuleSource, ResolvedModule, resolve_modules_with_std,
};
use lang_frontend::{
    ConstDecl, EnumDecl, FnDecl, Path, Program, StructDecl, TraitDecl, lex, parse_module,
};
use std::collections::BTreeMap;

type MethodIndexKey = (ModuleId, String, String);
type MethodPosition = (usize, usize, usize);

pub struct GraphModules {
    resolution: ModuleResolution,
    by_id: BTreeMap<ModuleId, usize>,
    by_path: BTreeMap<String, usize>,
    method_index: BTreeMap<MethodIndexKey, Vec<MethodPosition>>,
    trait_method_index: BTreeMap<String, Vec<MethodPosition>>,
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
        let mut method_index: BTreeMap<MethodIndexKey, Vec<MethodPosition>> = BTreeMap::new();
        let mut trait_method_index: BTreeMap<String, Vec<MethodPosition>> = BTreeMap::new();
        for (module_index, module) in resolution.modules.iter().enumerate() {
            for (impl_index, implementation) in module.program.impls.iter().enumerate() {
                let Some((definer, type_name)) =
                    resolve_impl_target(module, &implementation.target)
                else {
                    continue;
                };
                for (method_position, method) in implementation.methods.iter().enumerate() {
                    method_index
                        .entry((definer.clone(), type_name.clone(), method.name.text.clone()))
                        .or_default()
                        .push((module_index, impl_index, method_position));
                }
            }
            for (trait_index, declaration) in module.program.traits.iter().enumerate() {
                for (method_position, method) in declaration.methods.iter().enumerate() {
                    trait_method_index
                        .entry(method.name.text.clone())
                        .or_default()
                        .push((module_index, trait_index, method_position));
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

    pub fn modules_in_namespace(&self, namespace: &str) -> Vec<&ResolvedModule> {
        self.resolution
            .modules
            .iter()
            .filter(|module| module.id.namespace == namespace)
            .collect()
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

    fn module_functions(&self, id: &ModuleId, name: &str) -> Vec<(&ResolvedModule, &FnDecl)> {
        let Some(module) = self.module_by_id(id) else {
            return Vec::new();
        };
        if !module.exports.contains(name) {
            return Vec::new();
        }
        module
            .program
            .functions
            .iter()
            .filter(|function| function.name.text == name)
            .map(|function| (module, function))
            .collect()
    }

    pub fn exported_functions(&self, id: &ModuleId, name: &str) -> Vec<(&ResolvedModule, &FnDecl)> {
        self.module_functions(id, name)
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

    pub fn imported_functions(
        &self,
        current: &ResolvedModule,
        name: &str,
    ) -> Vec<(&ResolvedModule, &FnDecl)> {
        let Some(target) = current.imported_names.get(name) else {
            return Vec::new();
        };
        self.exported_functions(target, name)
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

    fn method_entry(
        &self,
        module_index: usize,
        impl_index: usize,
        method_position: usize,
    ) -> Option<(&ResolvedModule, &FnDecl)> {
        let module = self.resolution.modules.get(module_index)?;
        let implementation = module.program.impls.get(impl_index)?;
        let declaration = implementation.methods.get(method_position)?;
        Some((module, declaration))
    }

    pub fn method_declarations(
        &self,
        definer: &ModuleId,
        type_name: &str,
        method: &str,
    ) -> Vec<(&ResolvedModule, &FnDecl)> {
        let Some(entries) =
            self.method_index
                .get(&(definer.clone(), type_name.to_owned(), method.to_owned()))
        else {
            return Vec::new();
        };
        entries
            .iter()
            .filter_map(|&(module_index, impl_index, method_position)| {
                self.method_entry(module_index, impl_index, method_position)
            })
            .collect()
    }

    pub fn methods_by_name(&self, method: &str) -> Vec<(&ResolvedModule, &str, &FnDecl)> {
        self.method_index
            .iter()
            .filter(|((_, _, candidate), _)| candidate == method)
            .flat_map(|((_, type_name, _), entries)| {
                entries
                    .iter()
                    .filter_map(move |&(module_index, impl_index, method_position)| {
                        self.method_entry(module_index, impl_index, method_position)
                            .map(|(module, declaration)| (module, type_name.as_str(), declaration))
                    })
            })
            .collect()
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

    pub fn trait_method_declarations(
        &self,
        definer: &ModuleId,
        trait_name: &str,
        method: &str,
    ) -> Vec<(&ResolvedModule, &FnDecl)> {
        let Some((module, declaration)) = self.exported_trait(definer, trait_name) else {
            return Vec::new();
        };
        declaration
            .methods
            .iter()
            .filter(|candidate| candidate.name.text == method)
            .map(|candidate| (module, candidate))
            .collect()
    }

    pub fn trait_methods_by_name(&self, method: &str) -> Vec<(&ResolvedModule, &str, &FnDecl)> {
        let Some(entries) = self.trait_method_index.get(method) else {
            return Vec::new();
        };
        entries
            .iter()
            .filter_map(|&(module_index, trait_index, method_position)| {
                let module = self.resolution.modules.get(module_index)?;
                let declaration = module.program.traits.get(trait_index)?;
                let method = declaration.methods.get(method_position)?;
                Some((module, declaration.name.text.as_str(), method))
            })
            .collect()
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
