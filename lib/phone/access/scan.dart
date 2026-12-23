/// Walks over buttons in rows, for somebody who can only press one switch: first row by row, and
/// after a press button by button.
class Scan {
  Scan(this.rows) : assert(rows.isNotEmpty, 'something to choose from');

  /// How many buttons each row has.
  List<int> rows;
  int row = 0;

  /// The button in the row. Null while whole rows are gone through.
  int? item;

  /// The light goes on to the next one.
  void next() {
    final i = item;
    if (i == null) {
      row = (row + 1) % rows.length;
    } else if (i + 1 < rows[row]) {
      item = i + 1;
    } else {
      // Once through the row and nothing was chosen: it was the wrong row.
      item = null;
    }
  }

  /// A press. Gives the button that was chosen, or null when only the row was.
  (int, int)? pick() {
    final i = item;
    if (i == null && rows[row] > 1) {
      item = 0;
      return null;
    }
    return (row, i ?? 0);
  }

  /// From the start again, with other buttons if [rows] is given.
  void restart([List<int>? rows, int row = 0]) {
    this.rows = rows ?? this.rows;
    this.row = row.clamp(0, this.rows.length - 1);
    item = null;
  }
}
