//! Order execution. The [`Executor`] trait is the seam where a real on-chain
//! swap submitter (Jupiter, Jito bundle, etc.) drops in to replace paper fills.

pub mod paper;

use crate::model::Order;
use crate::portfolio::Fill;
use async_trait::async_trait;

/// Executes an [`Order`], returning the resulting [`Fill`] (or `None` if the
/// order could not be filled, e.g. nothing to sell).
#[async_trait]
pub trait Executor: Send {
    async fn execute(&mut self, order: &Order) -> anyhow::Result<Option<Fill>>;

    /// Snapshot the current portfolio for the strategy's next decision.
    fn portfolio(&self) -> &crate::portfolio::Portfolio;
}
