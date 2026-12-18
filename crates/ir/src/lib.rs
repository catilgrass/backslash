#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! The IR keeps effects explicit and models `await` as a terminator that leaves
//! one basic block and resumes at another. v0.1 only needs a linear graph, but
//! later conditionals and loops use the same block shape and labels.

use lang_frontend::{AnalyzedProgram, AnalyzedStmt};

/// Target-independent program ready for backend lowering.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Program {
    /// Validated data-pack namespace.
    pub namespace: String,
    /// Basic blocks in allocation order. Block zero is the entry block.
    pub blocks: Vec<Block>,
}

impl Program {
    /// Returns whether any block suspends at an `await`.
    #[must_use]
    pub fn is_coroutine(&self) -> bool {
        self.blocks
            .iter()
            .any(|block| matches!(block.terminator, Terminator::Suspend { .. }))
    }

    /// Returns the entry block.
    #[must_use]
    pub fn entry(&self) -> &Block {
        &self.blocks[0]
    }

    /// Returns a block by its index.
    #[must_use]
    pub fn block(&self, index: usize) -> Option<&Block> {
        self.blocks.get(index)
    }

    /// Checks structural invariants that every backend is allowed to rely on.
    ///
    /// # Errors
    ///
    /// Returns the first broken invariant.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.blocks.is_empty() {
            return Err(ValidationError {
                block: 0,
                message: "a program must have an entry block".to_owned(),
            });
        }
        for (index, block) in self.blocks.iter().enumerate() {
            if let Terminator::Suspend { next, .. } = block.terminator
                && next >= self.blocks.len()
            {
                return Err(ValidationError {
                    block: index,
                    message: format!("suspend target {next} is outside the program"),
                });
            }
        }
        Ok(())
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

/// Lowers an analyzed v0.1 program into basic blocks.
#[must_use]
pub fn lower(analyzed: &AnalyzedProgram) -> Program {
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
    Program {
        namespace: analyzed.namespace.clone(),
        blocks,
    }
}
