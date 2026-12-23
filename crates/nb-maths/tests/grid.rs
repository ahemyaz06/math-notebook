//! The grid a matrix is written in: keys pressed, and the words that should be heard. The products
//! and diagonals here were worked out by hand.

use nb_maths::grid::Key::*;
use nb_maths::grid::{Grid, Key};

fn press(g: &mut Grid, keys: &[Key]) -> String {
    keys.iter().map(|k| g.key(*k)).last().unwrap_or_default()
}
/// Digits typed as they come from the keyboard; > is Right, ; is Enter (the next row).
fn write(g: &mut Grid, text: &str) {
    for c in text.chars() {
        g.key(match c {
            '>' => Right,
            ';' => Enter,
            c => Type(c),
        });
    }
}
fn filled(text: &str) -> Grid {
    let mut g = Grid::new();
    write(&mut g, text);
    g
}

#[test]
fn numbers_go_in_without_enter() {
    let mut g = Grid::new();
    assert_eq!(g.size(), (5, 5));
    assert_eq!(g.here(), "Row 1, column 1: empty");
    assert_eq!(press(&mut g, &[Type('2')]), "2");
    assert_eq!(press(&mut g, &[Type('4')]), "24");
    assert_eq!(press(&mut g, &[Right]), "Column 2: empty");
    assert_eq!(press(&mut g, &[Type('-'), Type('7')]), "minus 7");
    assert_eq!(press(&mut g, &[Left]), "Column 1: 24");
    assert_eq!(press(&mut g, &[Down]), "Row 2: empty");
    assert_eq!(press(&mut g, &[Up, Space]), "Row 1, column 1: 24");
    // what is typed on a full cell takes its place, as in a spreadsheet
    assert_eq!(press(&mut g, &[Type('3')]), "3");
    assert_eq!(press(&mut g, &[Type('5'), Backspace]), "3");
    assert_eq!(press(&mut g, &[Backspace]), "empty");
    assert_eq!(press(&mut g, &[Right, Delete]), "empty");
}

#[test]
fn the_edges_are_said() {
    let mut g = filled("7");
    assert_eq!(press(&mut g, &[Left]), "First column. 7");
    assert_eq!(press(&mut g, &[Up]), "First row. 7");
    assert_eq!(press(&mut g, &[End]), "Column 5: empty");
    assert_eq!(press(&mut g, &[Right]), "Last column. Empty");
    assert_eq!(press(&mut g, &[Home]), "Column 1: 7");
    assert_eq!(press(&mut g, &[Right, Enter]), "Row 2, column 1: empty");
    assert_eq!(press(&mut g, &[Down, Down, Down, Down]), "Last row. Empty");
    assert_eq!(press(&mut g, &[Enter]), "Last row. Control+Enter puts the matrix in the document.");
}

#[test]
fn rows_and_columns_are_two_boxes() {
    let mut g = filled("1>2");
    assert_eq!(press(&mut g, &[Tab]), "Rows: 5. Up and Down change it.");
    assert_eq!(press(&mut g, &[Up]), "6 rows");
    assert_eq!(press(&mut g, &[Down, Down]), "4 rows");
    assert_eq!(press(&mut g, &[Tab]), "Columns: 5. Up and Down change it.");
    assert_eq!(press(&mut g, &[Down, Down, Down]), "2 columns");
    assert_eq!(press(&mut g, &[Tab]), "Row 1, column 2: 2");
    assert_eq!(press(&mut g, &[BackTab]), "Columns: 2. Up and Down change it.");
    // nothing typed is lost: the numbers come back with the column
    assert_eq!(press(&mut g, &[Down]), "1 column. What is in column 2 is left out. Up brings it back.");
    assert_eq!(press(&mut g, &[Down]), "1 column is the least.");
    assert_eq!(press(&mut g, &[Up]), "2 columns");
    assert_eq!(press(&mut g, &[Tab]), "Row 1, column 1: 1");
    assert_eq!(press(&mut g, &[Right]), "Column 2: 2");
    press(&mut g, &[Tab]);
    for _ in 0..30 {
        g.key(Up);
    }
    assert_eq!((g.size().0, press(&mut g, &[Up])), (20, "20 rows is the most.".to_string()));
    assert_eq!(press(&mut g, &[Type('3')]), "Up and Down change the number of rows. Tab goes on.");
}

#[test]
fn j_reads_in_a_straight_line() {
    //  1  2  3
    //  4  5  6
    //  7  8  9
    let mut g = filled("1>2>3;4>5>6;7>8>9");
    assert_eq!(press(&mut g, &[ReadRow]), "Row 3: 7, 8, 9");
    assert_eq!(press(&mut g, &[ReadColumn]), "Column 3: 3, 6, 9");
    assert_eq!(press(&mut g, &[Diagonal]), "Main diagonal: row 1, column 1: 1; row 2, column 2: 5; row 3, column 3: 9");
    assert_eq!(press(&mut g, &[Up, Diagonal]), "Diagonal down to the right: row 1, column 2: 2; row 2, column 3: 6");
    // again, without moving: the other way
    assert_eq!(press(&mut g, &[Diagonal]), "Diagonal down to the left: row 2, column 3: 6; row 3, column 2: 8");
    assert_eq!(press(&mut g, &[Diagonal]), "Diagonal down to the right: row 1, column 2: 2; row 2, column 3: 6");
    // the empty rows and columns after the numbers are not read
    assert_eq!(press(&mut g, &[Down, Down, ReadRow]), "Row 4 is empty.");
    // an empty cell among numbers is
    assert_eq!(press(&mut g, &[Up, Left, Delete, ReadRow]), "Row 3: 7, empty, 9");
}

#[test]
fn k_multiplies_the_line_heard() {
    let mut g = filled("1>2;3>4");
    // the row, when nothing was read
    assert_eq!(press(&mut g, &[Times]), "Row 2: 3 times 4 is 12");
    assert_eq!(press(&mut g, &[ReadColumn, Times]), "Column 2: 2 times 4 is 8");
    assert_eq!(press(&mut g, &[Diagonal, Times]), "Main diagonal: 1 times 4 is 4");
    assert_eq!(press(&mut g, &[Right, Left, Up, Diagonal, Diagonal, Times]), "Diagonal down to the left: 2 times 3 is 6");
    let product = |row: &str| press(&mut filled(row), &[Times]);
    assert_eq!(product("-2>3>-4"), "Row 1: minus 2 times 3 times minus 4 is 24");
    assert_eq!(product("0.1>0.2"), "Row 1: 0.1 times 0.2 is 0.02");
    assert_eq!(product("1/2>2/3"), "Row 1: 1 over 2 times 2 over 3 is 1 over 3");
    assert_eq!(product("-1/2>4"), "Row 1: minus 1 over 2 times 4 is minus 2");
    assert_eq!(product("5>0"), "Row 1: 5 times 0 is 0");
    assert_eq!(product("5"), "Row 1 has only one number, 5.");
    assert_eq!(product("5>x"), "Row 1, column 2 is x, not a number, so there is no product.");
    assert_eq!(product("5>>6"), "Row 1, column 2 is empty, so there is no product.");
    assert_eq!(product("1/0>6"), "Row 1, column 1 is 1 over 0, not a number, so there is no product.");
    assert_eq!(product(&["99999999999999999999"; 5].join(">")), "The product is too large to work out here.");
}

#[test]
fn letters_go_in_and_f2_is_for_j_and_k() {
    let mut g = Grid::new();
    assert_eq!(press(&mut g, &[Type('a')]), "a");
    // j and k are commands: their letters are not typed
    assert_eq!(press(&mut g, &[Type('j')]), "");
    assert_eq!(g.here(), "Row 1, column 1: a");
    assert_eq!(press(&mut g, &[Right, Letters]), "All letters are typed now, also j and k. Empty");
    assert_eq!(press(&mut g, &[Type('2'), Type('k')]), "2k");
    // while it is on, these keys only type, and Space is a space
    assert_eq!(press(&mut g, &[Times]), "");
    assert_eq!(press(&mut g, &[Right]), "Column 3: empty");
    assert_eq!(press(&mut g, &[Letters, Type('p'), Space, Type('o'), Type('r'), Space, Type('q')]), "p or q");
    // moving on ends it
    assert_eq!(press(&mut g, &[Left, Type('k')]), "");
    // on a full cell it goes on from what is there
    assert_eq!(press(&mut g, &[Letters]), "All letters are typed now, also j and k. 2k");
    assert_eq!(press(&mut g, &[Type('+'), Type('j')]), "2k+j");
}

#[test]
fn the_matrix_it_makes() {
    let made = |text: &str| filled(text).done().map(|d| (d.latex, d.said));
    // the empty rows and columns at the end of the first 5 by 5 are left out
    assert_eq!(made("1>2;3>4"), Ok((r"\begin{bmatrix} 1 & 2 \\ 3 & 4 \end{bmatrix}".into(), "2 by 2 matrix.".into())));
    assert_eq!(made("-1/2>x^2;a_1>sin(x)"), Ok((r"\begin{bmatrix} \frac{-1}{2} & x^{2} \\ a_{1} & \sin(x) \end{bmatrix}".into(), "2 by 2 matrix.".into())));
    // but a size that was chosen is kept, and a gap is never filled in silently
    let mut g = filled("1>2;3>4");
    press(&mut g, &[Tab, Down, Down]);
    assert_eq!(g.done().unwrap_err(), "Row 3, column 1 is empty. Type a number there, 0 if there is none.");
    assert_eq!(g.here(), "Row 3, column 1: empty");
    let mut g = filled("1>>3");
    assert_eq!(g.done().unwrap_err(), "Row 1, column 2 is empty. Type a number there, 0 if there is none.");
    assert_eq!(press(&mut g, &[Type('0')]), "0");
    assert_eq!(g.done().unwrap().said, "1 by 3 matrix.");
    assert_eq!(made("").unwrap_err(), "The matrix is empty. Type a number, or press Escape to go back.");
    // a slip in a cell is named, with its place
    let mut g = filled("1>3/;2>4");
    assert!(g.done().unwrap_err().starts_with("Row 1, column 2: "), "{:?}", g.done());
    assert_eq!(g.here(), "Row 1, column 2: 3 over");
    assert_eq!(made(".").unwrap_err(), "Row 1, column 1: this cannot stand in a cell.");
    let mut g = filled("2,5");
    assert_eq!(g.done().unwrap_err(), "Row 1, column 1: a comma parts two numbers. Write 2.5 with a point.");
}

#[test]
fn a_matrix_is_opened_again() {
    let latex = r"A = \begin{pmatrix} \dfrac{1}{2} & 2 \\ 3 & x^2 \end{pmatrix}^{-1}";
    let mut g = Grid::of(latex).unwrap();
    assert_eq!(g.size(), (2, 2));
    assert_eq!(g.here(), "Row 1, column 1: 1 over 2");
    assert!(!g.changed());
    // unchanged, it is the very same
    assert_eq!(g.done().unwrap().latex, latex);
    // changed: only that cell is, and what stands around it stays
    press(&mut g, &[Down, Type('5')]);
    assert!(g.changed());
    assert_eq!(g.done().unwrap().latex, r"A = \begin{pmatrix} \dfrac{1}{2} & 2 \\ 5 & x^2 \end{pmatrix}^{-1}");
    // what the grid cannot hold whole is not opened in it
    for latex in [
        "x^2",
        r"\begin{bmatrix} 1 & 2 \end{bmatrix}\begin{bmatrix} 3 \\ 4 \end{bmatrix}",
        r"\begin{pmatrix} a_{11} & \cdots \\ \vdots & \ddots \end{pmatrix}",
        r"\begin{array}{c|c} 1 & 2 \end{array}",
        r"\begin{cases} 1 & x > 0 \\ 2 & x < 0 \end{cases}",
        r"\begin{bmatrix} 1 & \\ 3 & 4 \end{bmatrix}",
    ] {
        assert!(Grid::of(latex).is_none(), "{latex}");
    }
    let wide = format!(r"\begin{{bmatrix}} {} \end{{bmatrix}}", vec!["1"; 21].join(" & "));
    assert!(Grid::of(&wide).is_none());
}

/// Any keys in any order: no stop, the place stays inside, and what is made is read back the same.
#[test]
fn keys_at_random() {
    let keys = [
        Left, Right, Up, Down, Right, Down, Home, End, Enter, Tab, BackTab, Space, Backspace, Delete, Letters, ReadRow, ReadColumn, Diagonal, Times, Type('1'), Type('2'), Type('0'), Type('-'),
        Type('/'), Type('x'), Type('j'), Type('.'), Type(','), Type('['), Type(']'), Type('&'), Type('é'),
    ];
    let (mut seed, mut made) = (7u64, 0);
    for _ in 0..3000 {
        let mut g = filled("1>2;3>4");
        for _ in 0..12 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            g.key(keys[(seed >> 9) as usize % keys.len()]);
            let ((r, c), (rows, columns)) = (g.at(), g.size());
            assert!(r < rows && c < columns);
        }
        if let Ok(d) = g.done() {
            made += 1;
            let mut again = Grid::of(&d.latex).unwrap_or_else(|| panic!("not opened again: {}", d.latex));
            assert_eq!(again.done().unwrap().latex, d.latex);
        }
    }
    assert!(made > 200, "{made}");
}
