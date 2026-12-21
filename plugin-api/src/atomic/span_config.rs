//! Placement of an atomic widget inside a MacroPad button span group.

use serde::Deserialize;
use smearor_commons_geometry::Cell;
use smearor_commons_geometry::Grid;
use smearor_commons_geometry::SpanGrid;

/// Physical placement of an atomic widget inside a button span group.
///
/// A span group is a set of `shape` buttons that the host renders as one
/// combined buffer (`key_width × cols`, `key_height × rows`) and slices
/// at the key edges. Every group member is its own widget instance
/// sharing `group`; `index` addresses this member in row-major order.
///
/// Deserializes the `span_group` / `span_index` / `span_rows` /
/// `span_cols` widget config keys — flattened into
/// [`AtomicWidgetConfig`](crate::AtomicWidgetConfig); a standalone
/// button is the default (`None` group, index `0`, `1×1` shape).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SpanConfig {
    /// Span group name — `None` marks a standalone button.
    #[serde(rename = "span_group")]
    pub group: Option<String>,
    /// This instance's row-major index inside `shape` (0 = first member).
    #[serde(rename = "span_index")]
    pub index: u32,
    /// Physical key columns of the span.
    #[serde(rename = "span_cols")]
    cols: u32,
    /// Physical key rows of the span.
    #[serde(rename = "span_rows")]
    rows: u32,
}

impl SpanConfig {
    /// The physical key grid the group occupies, `cols` × `rows`
    /// buttons; `0` clamps to `1` like [`Grid::new`].
    pub fn shape(&self) -> Grid {
        Grid::new(self.cols, self.rows)
    }

    /// `true` when this widget occupies a single button.
    pub fn is_standalone(&self) -> bool {
        let shape = self.shape();
        shape.cols() == 1 && shape.rows() == 1
    }

    /// `true` for the first member (`span_index` 0) — the member that
    /// owns shared state and drives updates for the whole group.
    pub fn is_primary(&self) -> bool {
        self.index == 0
    }

    /// This member's position inside the key grid — `None` when the
    /// configured `span_index` exceeds the span's capacity.
    pub fn member(&self) -> Option<Cell> {
        self.shape().cell(self.index)
    }

    /// A [`SpanGrid`] of `item_count` cells aligned to this span's key
    /// grid — cells subdivide keys (several per button) until the item
    /// count fills the span, then one cell per key and beyond that
    /// several cell rows per key.
    pub fn grid_for(&self, item_count: u32) -> SpanGrid {
        SpanGrid::for_items(self.shape(), item_count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_span_keys_from_widget_config() {
        let span: SpanConfig = serde_json::from_value(serde_json::json!({"span_group": "world", "span_index": 2, "span_rows": 2, "span_cols": 3})).unwrap();
        assert_eq!(span.group.as_deref(), Some("world"));
        assert_eq!(span.index, 2);
        assert_eq!(span.shape(), Grid::new(3, 2));
    }

    #[test]
    fn defaults_to_a_standalone_button() {
        let span: SpanConfig = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(span.is_standalone());
        assert_eq!(span.group, None);
    }
}
