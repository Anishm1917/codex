//! Human-readable end-of-run report for the paper portfolio.

use crate::portfolio::Portfolio;

/// Render a P&L + positions summary as a printable string.
pub fn render(p: &Portfolio) -> String {
    let equity = p.equity_sol();
    let total_pnl = equity - p.start_sol;
    let ret_pct = if p.start_sol > 0.0 {
        total_pnl / p.start_sol * 100.0
    } else {
        0.0
    };

    let mut out = String::new();
    out.push_str("\n===== Paper Trading Report =====\n");
    out.push_str(&format!("Starting balance : {:>12.4} SOL\n", p.start_sol));
    out.push_str(&format!("Cash             : {:>12.4} SOL\n", p.cash_sol));
    out.push_str(&format!("Positions value  : {:>12.4} SOL\n", p.positions_value()));
    out.push_str(&format!("Equity           : {:>12.4} SOL\n", equity));
    out.push_str("--------------------------------\n");
    out.push_str(&format!("Realized P&L     : {:>12.4} SOL\n", p.realized_pnl_sol));
    out.push_str(&format!("Unrealized P&L   : {:>12.4} SOL\n", p.unrealized_pnl_sol()));
    out.push_str(&format!("Fees paid        : {:>12.4} SOL\n", p.fees_paid_sol));
    out.push_str(&format!(
        "Total P&L        : {:>12.4} SOL  ({:+.2}%)\n",
        total_pnl, ret_pct
    ));
    out.push_str(&format!("Fills            : {:>12}\n", p.fills.len()));

    if !p.positions.is_empty() {
        out.push_str("\nOpen positions:\n");
        let mut rows: Vec<_> = p.positions.iter().collect();
        rows.sort_by(|a, b| {
            b.1.value_sol()
                .partial_cmp(&a.1.value_sol())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for (mint, pos) in rows {
            let name = pos.symbol.clone().unwrap_or_else(|| short(mint));
            let upnl = pos.value_sol() - pos.cost_sol;
            out.push_str(&format!(
                "  {:<12} qty={:>14.4}  cost={:>9.4}  value={:>9.4}  uPnL={:>+9.4} SOL\n",
                name,
                pos.qty,
                pos.cost_sol,
                pos.value_sol(),
                upnl
            ));
        }
    }
    out.push_str("================================\n");
    out
}

fn short(s: &str) -> String {
    if s.len() <= 8 {
        s.to_string()
    } else {
        format!("{}..{}", &s[..4], &s[s.len() - 4..])
    }
}
