#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! The IR keeps effects explicit and models `await` as a terminator that leaves
//! one basic block and resumes at another. Every analyzed function lowers to
//! its own block list; only `main` may suspend in v0.1.

use lang_frontend::{AnalyzedFunction, AnalyzedIntExpr, AnalyzedProgram, AnalyzedStmt};

/// Target-independent program ready for backend lowering.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Program {
    /// Validated data-pack namespace.
    pub namespace: String,
    /// Functions in declaration order. One is always named `main`.
    pub functions: Vec<Function>,
}

impl Program {
    /// Returns the required entry function.
    ///
    /// # Panics
    ///
    /// Panics if called on an invalid program without `fn main`.
    #[must_use]
    pub fn main_function(&self) -> &Function {
        // UNWRAP: lowering and validation require exactly one fn main.
        self.functions
            .iter()
            .find(|function| function.name == "main")
            .expect("an IR program always has fn main")
    }

    /// Returns whether the main function suspends at an `await`.
    #[must_use]
    pub fn is_coroutine(&self) -> bool {
        self.main_function().is_coroutine()
    }

    /// Checks structural invariants that every backend is allowed to rely on.
    ///
    /// # Errors
    ///
    /// Returns the first broken invariant.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.functions.is_empty() {
            return Err(ValidationError {
                block: 0,
                message: "a program must have a main function".to_owned(),
            });
        }
        let main_count = self
            .functions
            .iter()
            .filter(|function| function.name == "main")
            .count();
        if main_count != 1 {
            return Err(ValidationError {
                block: 0,
                message: format!(
                    "a program must have exactly one main function, found {main_count}"
                ),
            });
        }
        for (function_index, function) in self.functions.iter().enumerate() {
            if function.blocks.is_empty() {
                return Err(ValidationError {
                    block: function_index,
                    message: format!("function `{}` has no entry block", function.name),
                });
            }
            for (block_index, block) in function.blocks.iter().enumerate() {
                if let Terminator::Suspend { next, .. } = block.terminator
                    && next >= function.blocks.len()
                {
                    return Err(ValidationError {
                        block: block_index,
                        message: format!(
                            "suspend target {next} in `{}` is outside the function",
                            function.name
                        ),
                    });
                }
                for operation in &block.operations {
                    if let Operation::Call { function: callee } = operation
                        && !self
                            .functions
                            .iter()
                            .any(|candidate| &candidate.name == callee)
                    {
                        return Err(ValidationError {
                            block: block_index,
                            message: format!(
                                "function `{}` calls unknown function `{callee}`",
                                function.name
                            ),
                        });
                    }
                    if let Operation::Let { slot, .. } | Operation::Assign { slot, .. } = operation
                        && *slot >= function.local_count
                    {
                        return Err(ValidationError {
                            block: block_index,
                            message: format!(
                                "local slot {slot} in `{}` is outside its {} slots",
                                function.name, function.local_count
                            ),
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

/// One lowered function and its visibility.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Function {
    /// Name within the namespace.
    pub name: String,
    /// Whether the backend exports the function at `namespace:name`.
    ///
    /// `main` is always exported as the namespace entry even when written
    /// without `pub`.
    pub public: bool,
    /// Number of runtime local slots allocated for this function.
    pub local_count: u32,
    /// Basic blocks in allocation order. Block zero is the entry block.
    pub blocks: Vec<Block>,
}

impl Function {
    /// Returns whether any block suspends at an `await`.
    #[must_use]
    pub fn is_coroutine(&self) -> bool {
        self.blocks
            .iter()
            .any(|block| matches!(block.terminator, Terminator::Suspend { .. }))
    }

    /// Returns the entry block.
    ///
    /// # Panics
    ///
    /// Panics if called on an invalid function with no blocks.
    #[must_use]
    pub fn entry(&self) -> &Block {
        &self.blocks[0]
    }

    /// Returns a block by its index.
    #[must_use]
    pub fn block(&self, index: usize) -> Option<&Block> {
        self.blocks.get(index)
    }
}

/// One basic block: ordered effects followed by one terminator.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Block {
    /// Effects in source order.
    pub operations: Vec<Operation>,
    /// How control leaves the block.
    pub terminator: Terminator,
}

/// A target-neutral effect.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Operation {
    /// Send a text component to a selector.
    Tellraw {
        /// Selector literal.
        selector: String,
        /// Plain text payload, not yet JSON-escaped.
        text: String,
    },
    /// A verbatim command that must be emitted without reordering.
    Raw {
        /// Single command line without leading slash or newlines.
        command: String,
    },
    /// Call another function in the same namespace.
    Call {
        /// Callee name in the same namespace.
        function: String,
    },
    /// Declare and initialize a runtime integer local.
    Let {
        /// Local slot index.
        slot: u32,
        /// Runtime integer initializer.
        value: AnalyzedIntExpr,
    },
    /// Assign a runtime integer local.
    Assign {
        /// Local slot index.
        slot: u32,
        /// Runtime integer value.
        value: AnalyzedIntExpr,
    },
}

/// How a basic block ends.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Terminator {
    /// Suspend for `ticks` and resume at block `next`.
    Suspend {
        /// Tick count in `1..=1_000_000`.
        ticks: u32,
        /// Resume block index.
        next: usize,
    },
    /// Finish the program.
    #[default]
    Return,
}

/// A broken structural invariant in an IR program.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidationError {
    /// Block involved in the failure.
    pub block: usize,
    /// Human-readable explanation.
    pub message: String,
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "IR block {}: {}", self.block, self.message)
    }
}

impl std::error::Error for ValidationError {}

/// Lowers an analyzed program into one block graph per function.
#[must_use]
pub fn lower(analyzed: &AnalyzedProgram) -> Program {
    Program {
        namespace: analyzed.namespace.clone(),
        functions: analyzed.functions.iter().map(lower_function).collect(),
    }
}

fn lower_function(analyzed: &AnalyzedFunction) -> Function {
    let mut blocks = vec![Block::default()];
    let mut current = 0_usize;
    for statement in &analyzed.statements {
        match statement {
            AnalyzedStmt::Tellraw { selector, text, .. } => {
                blocks[current].operations.push(Operation::Tellraw {
                    selector: selector.clone(),
                    text: text.clone(),
                });
            }
            AnalyzedStmt::Raw { command, .. } => blocks[current].operations.push(Operation::Raw {
                command: command.clone(),
            }),
            AnalyzedStmt::Call { function, .. } => {
                blocks[current].operations.push(Operation::Call {
                    function: function.clone(),
                });
            }
            AnalyzedStmt::Let { slot, value, .. } => {
                blocks[current].operations.push(Operation::Let {
                    slot: *slot,
                    value: value.clone(),
                });
            }
            AnalyzedStmt::Assign { slot, value, .. } => {
                blocks[current].operations.push(Operation::Assign {
                    slot: *slot,
                    value: value.clone(),
                });
            }
            AnalyzedStmt::Wait { ticks, .. } => {
                let next = blocks.len();
                blocks[current].terminator = Terminator::Suspend {
                    ticks: *ticks,
                    next,
                };
                blocks.push(Block::default());
                current = next;
            }
        }
    }
    blocks[current].terminator = Terminator::Return;
    Function {
        name: analyzed.name.clone(),
        public: analyzed.public,
        local_count: analyzed.local_count,
        blocks,
    }
}
