//! Logical recursion limits, shared by the parser and tree builders. Count
//! active calls, not tokens, so long flat formulas do not spend the budget.

use core::cell::Cell;

use crate::types::{ParseError, ParseErrorKind};

pub(crate) const MAX_GROUP_DEPTH: usize = 32;
// A single TeX construct may produce several nested output elements.
const MAX_MARKUP_DEPTH: usize = 192;

std::thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

pub(crate) struct Nesting(usize);

impl Nesting {
    pub(crate) fn remaining_groups() -> usize {
        MAX_GROUP_DEPTH.saturating_sub(DEPTH.get())
    }

    #[inline]
    pub(crate) fn group() -> Result<Self, ParseError> {
        Self::enter(MAX_GROUP_DEPTH)
    }

    #[inline]
    pub(crate) fn markup() -> Result<Self, ParseError> {
        Self::enter(MAX_MARKUP_DEPTH)
    }

    #[inline]
    fn enter(limit: usize) -> Result<Self, ParseError> {
        let depth = DEPTH.get();
        if depth >= limit {
            return Err(ParseErrorKind::NestingLimitExceeded { limit }.into());
        }
        DEPTH.set(depth + 1);
        Ok(Self(depth))
    }
}

impl Drop for Nesting {
    #[inline]
    fn drop(&mut self) {
        DEPTH.set(self.0);
    }
}
