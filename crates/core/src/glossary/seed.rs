//! Common terms of scientific writing, offered to every new library as `pending`
//! proposals. The user approves or rejects them like any agent's proposal; nothing
//! here is ever approved directly.

use super::storage::{GlossaryError, ProposeOutcome, TermInput, propose_term};
use crate::settings;
use crate::store::Store;

/// Who the seed proposals are recorded as.
pub const SEED_PROPOSER: &str = "paperz-seed";

/// Set once the seed terms have been proposed, so that terms the user rejected or
/// deleted are not offered again.
const SEEDED_KEY: &str = "glossary.seeded";

/// English term and its Vietnamese translation; `None` keeps the term in English.
pub const SEED_TERMS: &[(&str, Option<&str>)] = &[
    ("dataset", Some("tập dữ liệu")),
    ("baseline", Some("mô hình cơ sở")),
    ("fine-tuning", Some("tinh chỉnh")),
    ("pre-training", Some("tiền huấn luyện")),
    ("ablation study", Some("nghiên cứu cắt bỏ")),
    ("benchmark", Some("bộ đánh giá chuẩn")),
    ("state of the art", Some("tiên tiến nhất")),
    ("ground truth", Some("nhãn thực")),
    ("overfitting", Some("quá khớp")),
    ("loss function", Some("hàm mất mát")),
    ("neural network", Some("mạng nơ-ron")),
    ("training set", Some("tập huấn luyện")),
    ("test set", Some("tập kiểm tra")),
    ("validation set", Some("tập kiểm định")),
    ("hyperparameter", Some("siêu tham số")),
    ("learning rate", Some("tốc độ học")),
    ("attention mechanism", Some("cơ chế chú ý")),
    ("reinforcement learning", Some("học tăng cường")),
    ("supervised learning", Some("học có giám sát")),
    ("unsupervised learning", Some("học không giám sát")),
    ("encoder", Some("bộ mã hóa")),
    ("decoder", Some("bộ giải mã")),
    ("Transformer", None),
];

/// Proposes [`SEED_TERMS`] as pending terms, once per library. Returns how many new
/// proposals were written; 0 when the library was seeded before.
pub async fn seed_terms(store: &Store) -> Result<usize, GlossaryError> {
    if settings::get(store, SEEDED_KEY).await?.is_some() {
        return Ok(0);
    }
    let mut proposed = 0;
    for (source, target) in SEED_TERMS {
        let input = match target {
            Some(target) => TermInput::translated(*source, *target),
            None => TermInput::keep_english(*source),
        };
        if let ProposeOutcome::Proposed { .. } = propose_term(store, &input, SEED_PROPOSER).await? {
            proposed += 1;
        }
    }
    settings::set(store, SEEDED_KEY, "1").await?;
    Ok(proposed)
}
