package exact.android.images;

import android.graphics.Bitmap;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Holds a square picture for every URL but `loading` and the `missing` ones. */
public final class ImageStore {
    public int side = 100;
    public final Map<String, Integer> sides = new HashMap<>();
    public final Set<String> missing = new HashSet<>();
    public final List<String> asked = new ArrayList<>();

    public Bitmap getOrFetch(String url, int width, int height, int fit) {
        asked.add(url);
        if (url.isEmpty() || url.equals("loading") || missing.contains(url)) return null;
        int size = sides.getOrDefault(url, side);
        return Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
    }
}
