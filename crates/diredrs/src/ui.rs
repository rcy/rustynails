//! Rendering with ratatui.

use ratatui::layout::Rect;
use ratatui::text::{Line as RLine, Text};
use ratatui::widgets::{Clear, Paragraph};
use ratatui::Frame;

use crate::app::{App, ImagePane, Kind, Prompt, SplitAxis, WindowView};
use emacs::buffer::Style;
use emacs::ui::*;

pub fn draw(frame: &mut Frame, app: &mut App) {
    app.capture_echo_message();
    let minibuffer_height = app.minibuffer_height();
    let FrameLayout {
        panes,
        dividers,
        minibuffer,
    } = layout_frame(frame.area(), app.window_tree(), minibuffer_height);

    app.set_window_areas(
        panes
            .iter()
            .map(|(id, buffer_area, _)| (*id, *buffer_area))
            .collect(),
    );
    let active_id = app.active_window_id();
    let active_area = panes
        .iter()
        .find(|(id, _, _)| *id == active_id)
        .map(|(_, buffer_area, _)| *buffer_area)
        .unwrap_or(frame.area());
    app.prepare_active_view(active_area.width as usize, active_area.height as usize);

    let mut image_panes = Vec::new();
    for &(id, buffer_area, mode_area) in &panes {
        let Some(window) = app.window(id) else {
            continue;
        };
        let active = id == active_id;
        let view = if active {
            let buffer = &app.buffers[window.buffer].buffer;
            WindowView {
                point: buffer.point(),
                scroll: buffer.scroll(),
                scroll_sub: buffer.scroll_sub(),
                width: buffer.width(),
            }
        } else {
            window.view
        };
        if app.buffers[window.buffer].kind == Kind::Image {
            image_panes.push(ImagePane {
                buffer: window.buffer,
                area: buffer_area,
            });
            frame.render_widget(Clear, buffer_area);
        } else {
            draw_buffer(frame, app, window.buffer, buffer_area, view, active);
        }
        let minor = app.spell_mode_line(window.buffer).unwrap_or_default();
        draw_mode_line(
            frame,
            mode_area,
            ModeLineView {
                number: app.window_number(id),
                name: &app.mode_line_name_for(window.buffer),
                mode: &app.mode_line_mode_for(window.buffer),
                line: view.point.row + 1,
                minor: &minor,
                active,
            },
            |_, _| {},
        );
    }
    for divider in &dividers {
        if divider.axis == SplitAxis::Right {
            draw_vertical_border(frame, divider.rect);
        }
    }
    app.set_image_panes(image_panes);
    app.set_dividers(dividers);
    if app.show_window_numbers() {
        draw_window_numbers(frame, app.cursor_style, &panes, |id| app.window_number(id));
    }
    draw_minibuffer(
        frame,
        minibuffer,
        MinibufferView {
            prompt: app.prompt_view(),
            completions: None,
            search: &app.search,
            message: app.message.as_deref(),
            message_cursor: app.message_cursor(),
            cursor_style: app.cursor_style,
            show_prompt_cursor: true,
            prompt_below_candidates: false,
        },
    );
}

fn draw_buffer(
    frame: &mut Frame,
    app: &App,
    idx: usize,
    area: Rect,
    view: WindowView,
    active: bool,
) {
    let height = area.height as usize;
    let width = area.width as usize;
    if height == 0 || width == 0 {
        return;
    }
    let buf = &app.buffers[idx].buffer;
    let cursor_point = display_point(&app.search, view.point);

    let highlights = if active && app.search.active && !app.search.query.is_empty() {
        buf.matches(&app.search.query)
    } else {
        Vec::new()
    };
    let current_match = if active && app.search.active {
        app.search.match_end.and_then(|end| {
            (end.row == view.point.row && end.col > view.point.col)
                .then(|| (view.point, end.col - view.point.col))
        })
    } else {
        None
    };
    // Hex view: the byte under point, highlighted in its hex and ASCII forms
    // with a background colour (Emacs's `highlight` face), not reverse video.
    let hex_highlights = if active {
        app.hexl_highlights()
    } else {
        Vec::new()
    };

    // Rendering starts at the persisted view top; the buffer keeps the point
    // visible (wrapping-aware), so the view does not drift as point moves.
    let last_line = buf.len().saturating_sub(1);
    let mut lines: Vec<RLine> = Vec::with_capacity(height);
    let mut row = view.scroll.min(last_line);
    let mut sub = view.scroll_sub;
    while row <= last_line && lines.len() < height {
        let mut cells = line_cells(buf.line(row));
        apply_highlights(
            &mut cells,
            row,
            &highlights,
            current_match,
            app.theme.lazy_highlight,
            app.theme.isearch,
        );
        apply_spell_highlight(&mut cells, app.spell_highlight(idx, row), app.theme.isearch);
        apply_background(&mut cells, row, &hex_highlights, app.theme.hex_highlight);
        if active && row == cursor_point.row && matches!(app.prompt, Prompt::None) {
            place_cursor(&mut cells, cursor_point.col, app.cursor_style);
        }

        let total = cells.len();
        if total == 0 {
            lines.push(to_rline(&[]));
        } else {
            let sub = sub.min(total.saturating_sub(1) / width);
            let mut start = (sub * width).min(total);
            while start < total && lines.len() < height {
                let end = (start + width).min(total);
                lines.push(to_rline(&cells[start..end]));
                start += width;
            }
        }
        row += 1;
        sub = 0;
    }

    frame.render_widget(Paragraph::new(Text::from(lines)), area);
}

fn apply_spell_highlight(cells: &mut [(char, Style)], range: Option<(usize, usize)>, style: Style) {
    let Some((start, end)) = range else {
        return;
    };
    for cell in cells.iter_mut().take(end).skip(start) {
        cell.1 = style;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use emacs::buffer::{Color, Line, Pos, Style};
    use emacs::search::{Search, SearchDirection};

    #[test]
    fn control_chars_render_as_spaces() {
        let cells = line_cells(&Line::plain("a\tb"));
        assert_eq!(cells.len(), 3);
        assert_eq!(cells[1].0, ' ');
    }

    #[test]
    fn cursor_style_is_independent_of_the_text_under_it() {
        let mut cells = vec![('a', Style::fg(Color::Green).bold())];
        let cursor = Style::fg(Color::Black).bg(Color::Yellow);
        place_cursor(&mut cells, 0, cursor);
        assert_eq!(cells[0].1, cursor);
    }

    #[test]
    fn isearch_uses_lazy_highlight_for_other_matches() {
        let mut cells = vec![('a', Style::default()); 8];
        let lazy = Style::fg(Color::White).bg(Color::Rgb(0x66, 0x8b, 0x8b));
        let isearch = Style::fg(Color::Rgb(0x8b, 0x23, 0x23)).bg(Color::Rgb(0xee, 0x79, 0x9f));
        let highlights = vec![(Pos::new(0, 0), 2), (Pos::new(0, 4), 2)];
        apply_highlights(
            &mut cells,
            0,
            &highlights,
            Some((Pos::new(0, 0), 2)),
            lazy,
            isearch,
        );
        assert_eq!(cells[0].1.bg, isearch.bg);
        assert_eq!(cells[0].1.color, isearch.color);
        assert_eq!(cells[4].1.bg, lazy.bg);
        assert_eq!(cells[4].1.color, Style::default().color);
    }

    #[test]
    fn isearch_cursor_sits_at_the_match_edge() {
        let mut search = Search {
            active: true,
            direction: SearchDirection::Forward,
            match_end: Some(Pos::new(0, 4)),
            ..Search::default()
        };
        assert_eq!(display_point(&search, Pos::new(0, 0)), Pos::new(0, 4));
        search.direction = SearchDirection::Backward;
        assert_eq!(display_point(&search, Pos::new(0, 0)), Pos::new(0, 0));
    }
}
