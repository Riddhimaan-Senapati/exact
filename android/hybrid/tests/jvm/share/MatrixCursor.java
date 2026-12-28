package android.database;

import java.util.ArrayList;

public class MatrixCursor {
    public final String[] columns;
    public final ArrayList<Object> values = new ArrayList<>();
    public int count;
    public MatrixCursor(String[] columns) { this.columns = columns; }
    public RowBuilder newRow() { count++; return new RowBuilder(); }
    public class RowBuilder {
        public RowBuilder add(Object value) { values.add(value); return this; }
    }
}
