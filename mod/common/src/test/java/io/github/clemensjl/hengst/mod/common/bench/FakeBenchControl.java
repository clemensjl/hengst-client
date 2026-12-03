package io.github.clemensjl.hengst.mod.common.bench;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Records what the measuring run asks of the game. Fields are the game's answers. */
class FakeBenchControl implements BenchControl {
    final List<String> calls = new ArrayList<>();
    boolean title;
    boolean focused = true;
    boolean alive = true;
    List<String> commands = Arrays.asList("time set 6000", "weather clear");
    int views;
    float yaw;
    float pitch;
    /** Runs inside stopGame, before it is recorded (for example to read the result file at that moment). */
    Runnable onStop;

    @Override public boolean titleScreenShown() { return title; }

    @Override public void openOrCreateWorld(String name, long seed) { calls.add("open " + name + " " + seed); }

    @Override public List<String> setupCommands() { return commands; }

    @Override public void runServerCommand(String command) { calls.add("command " + command); }

    @Override public void setView(float yaw, float pitch) { views++; this.yaw = yaw; this.pitch = pitch; }

    @Override public boolean windowFocused() { return focused; }

    @Override public boolean playerAlive() { return alive; }

    @Override public String glRenderer() { return "Test GPU/PCIe/SSE2"; }

    @Override public int loadedModCount() { return 3; }

    @Override public void stopGame() {
        if (onStop != null) {
            onStop.run();
        }
        calls.add("stop");
    }
}
