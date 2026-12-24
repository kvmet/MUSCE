//! Public presentation data shared by the text and structured transports.
use serde::Serialize;

/// Each leaf contains only information approved for this recipient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum RenderNode {
    Paragraphs(Vec<RenderNode>),
    Lines(Vec<RenderNode>),
    Inline(Vec<RenderNode>),
    Heading(String),
    Text(String),
    Mention(String),
    List {
        items: Vec<String>,
        last_separator: &'static str,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum RenderError {
    Depth,
    NodeCount,
    TextSize,
}

impl RenderNode {
    pub fn text(&self) -> Result<String, RenderError> {
        let mut output = String::new();
        let mut remaining = 4096;
        self.write(&mut output, 0, &mut remaining)?;
        Ok(output)
    }

    fn write(
        &self,
        out: &mut String,
        depth: usize,
        remaining: &mut usize,
    ) -> Result<(), RenderError> {
        fn append(out: &mut String, text: &str) -> Result<(), RenderError> {
            if out.len() + text.len() > 64 * 1024 {
                return Err(RenderError::TextSize);
            }
            out.push_str(text);
            Ok(())
        }

        if depth > 32 {
            return Err(RenderError::Depth);
        }
        *remaining = remaining.checked_sub(1).ok_or(RenderError::NodeCount)?;
        let (children, separator) = match self {
            Self::Paragraphs(nodes) => (nodes, "\n\n"),
            Self::Lines(nodes) => (nodes, "\n"),
            Self::Inline(nodes) => (nodes, ""),
            Self::Heading(text) | Self::Text(text) | Self::Mention(text) => {
                return append(out, text);
            }
            Self::List {
                items,
                last_separator,
            } => {
                *remaining = remaining
                    .checked_sub(items.len())
                    .ok_or(RenderError::NodeCount)?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        append(
                            out,
                            if i + 1 == items.len() {
                                last_separator
                            } else {
                                ", "
                            },
                        )?;
                    }
                    append(out, item)?;
                }
                return Ok(());
            }
        };
        for (i, child) in children.iter().enumerate() {
            if i > 0 {
                append(out, separator)?;
            }
            child.write(out, depth + 1, remaining)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_limits_include_separators_and_list_items() {
        let list = RenderNode::List {
            items: vec![String::new(); 4096],
            last_separator: " and ",
        };
        assert_eq!(list.text(), Err(RenderError::NodeCount));
        let mut node = RenderNode::Text("x".repeat(65536));
        assert_eq!(node.text().unwrap().len(), 65536);
        assert_eq!(
            RenderNode::Lines(vec![node.clone(), RenderNode::Text(String::new())]).text(),
            Err(RenderError::TextSize)
        );
        for _ in 0..33 {
            node = RenderNode::Inline(vec![node]);
        }
        assert_eq!(node.text(), Err(RenderError::Depth));
    }
}
