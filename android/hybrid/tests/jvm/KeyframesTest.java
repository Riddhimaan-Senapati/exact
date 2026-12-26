package exact.android;

import android.content.Context;
import android.content.res.AssetManager;
import android.graphics.Canvas;
import android.view.Choreographer;
import android.view.View;
import exact.android.images.ImageStore;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import kotlin.Unit;
import static exact.android.SceneKt.*;

/** The canvas around the shared player: when keyframes start, what they draw and when frames stop. */
final class KeyframesTest {
    private final SceneState scene = new SceneState();
    private final SceneNode page = new SceneNode(1);
    private final SceneNode box = new SceneNode(2);
    private final ExactCanvasView canvas;

    private KeyframesTest() {
        var context = new Context();
        context.getResources().getDisplayMetrics().density = 1f;
        page.setWidth(400);
        page.setHeight(700);
        page.setChildren(new int[]{2});
        box.setParentId(1);
        box.setFlags(FLAG_PRESSABLE);
        box.setWidth(200);
        box.setHeight(80);
        box.setBgColor(0xFF808080);
        box.setOpacity(0);
        scene.getNodes().put(1, page);
        scene.getNodes().put(2, box);
        scene.setRoots(new int[]{1});
        canvas = new ExactCanvasView(context, scene, new TextMeasurer(1, null, null),
                new ImageStore(), new ExactVectorRenderer(new AssetManager()), new ExactThemeState(),
                (revision, id, generation) -> Unit.INSTANCE, (id, y) -> Unit.INSTANCE,
                (rev, id, gen, kind, value) -> Unit.INSTANCE, () -> Unit.INSTANCE);
        canvas.setSizeForTest(400, 700);
        KeyframesNative.played.clear();
        Native.style = null;
        Native.active = true;
    }

    /** The row that Rust writes for a box at rest with keyframes, or without them. */
    private void row(String wire) {
        var text = wire.getBytes(StandardCharsets.UTF_8);
        var row = ByteBuffer.allocate(96 + text.length).order(ByteOrder.LITTLE_ENDIAN);
        row.putInt(0x4e544f4d).putInt(1).putInt(2).putInt(0).putInt(0).putInt(0);
        row.putFloat(0).putFloat(0).putFloat(1).putFloat(1);
        row.putInt(wire.isEmpty() ? 0 : 128 | 16 | 32 | 256).put(new byte[24]);
        if (!wire.isEmpty()) row.putFloat(0).putFloat(0).putFloat(0).putInt(text.length).put(text);
        CanvasMotionKt.readMotion(scene, row.flip());
        check(!row.hasRemaining(), "the row left bytes unread");
        update();
    }

    private void update() {
        scene.setGesturesVersion(scene.getGesturesVersion() + 1);
        canvas.onSceneUpdated();
    }

    private static void check(boolean ok, String why) {
        if (!ok) throw new AssertionError(why);
    }

    private static void played(String... rows) {
        check(KeyframesNative.played.equals(List.of(rows)), "played " + KeyframesNative.played);
    }

    private boolean pressable() {
        return CanvasPointerKt.hitTest(canvas, 100, 40, 0, false).getPressableId() == 2;
    }

    private void drawsTheSampleOverTheRestingStyles() {
        check(!pressable(), "a box at zero opacity took a press");
        Native.style = new double[]{0, 24, 1, 0, 0.5, Double.NaN, 0, 0, 1};
        row("enter");
        played("4294967298 enter false");
        var shown = canvas.gestureTransform$main(2);
        check(shown.getTy() == 24 && shown.getOpacityOverride() == 0.5f, "lost the sample");
        check(pressable(), "a box that keyframes show took no press");
        var draw = new Canvas() {
            @Override public boolean isHardwareAccelerated() { return false; }
        };
        canvas.draw(draw);
        check(draw.ops.stream().anyMatch(op -> op.op.equals("saveLayerAlpha") && op.alpha == 128), "missing fade");
        Choreographer.tick();
        played("4294967298 enter false");
        row("");
        check(canvas.gestureTransform$main(2) == null && !pressable(), "a stopped animation still shows");
    }

    private void asksForFramesOnlyWhileShown() {
        page.setFlags(FLAG_COVERED);
        row("spin");
        check(KeyframesNative.played.isEmpty() && !Choreographer.hasPending(), "played on a covered page");
        page.setFlags(0);
        update();
        played("4294967298 spin false");
        Choreographer.tick();
        check(Choreographer.hasPending(), "an endless animation stopped");

        canvas.setWindowVisibilityForTest(View.INVISIBLE);
        Choreographer.tick();
        check(!Choreographer.hasPending(), "frames behind another app");
        canvas.setWindowVisibilityForTest(View.VISIBLE);
        check(Choreographer.hasPending(), "the animation did not go on");
        played("4294967298 spin false");

        Native.active = false;
        Choreographer.tick();
        check(!Choreographer.hasPending(), "a finished animation still asks for frames");
    }

    private void leavesTheEndToThePlayerWithoutAnimators() {
        android.animation.ValueAnimator.enabled = false;
        row("enter");
        android.animation.ValueAnimator.enabled = true;
        played("4294967298 enter true");
    }

    static void run() {
        new KeyframesTest().drawsTheSampleOverTheRestingStyles();
        new KeyframesTest().asksForFramesOnlyWhileShown();
        new KeyframesTest().leavesTheEndToThePlayerWithoutAnimators();
        Native.style = null;
        Native.active = false;
        System.out.println("KeyframesTest passed");
    }
}

final class KeyframesNative {
    static final List<String> played = new ArrayList<>();

    static boolean play(long handle, long node, String wire, double now, boolean still) {
        if (!wire.isEmpty()) played.add(node + " " + wire + " " + still);
        return true;
    }
}
