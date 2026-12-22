package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import java.lang.reflect.Field;
import java.util.List;
import java.util.concurrent.Callable;
import java.util.concurrent.TimeUnit;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.hud.ChatHud;
import net.minecraft.client.gui.hud.ChatHudLine;
import net.minecraft.client.gui.screen.ChatScreen;
import net.minecraft.client.gui.widget.TextFieldWidget;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.text.LiteralText;
import org.apache.logging.log4j.LogManager;
import org.apache.logging.log4j.Logger;

/**
 * M6 in a 1.8.9 single-player world: chat (42), nick hider (47), own nametag (35) and the sender of auto text (46).
 * Prepared, not yet run in the game. AutoGG needs a server host and a trigger line from it: that part is a step of the
 * manual test on a local test server (docs), not of this class. Called from the game test thread, never the client
 * thread.
 */
final class LegacyChatGameSteps {
    private static final Logger LOGGER = LogManager.getLogger("hengst-gametest");

    private LegacyChatGameSteps() {}

    static void run(final HengstCore core) throws Exception {
        try {
            chat(core);
            names(core);
            sender();
        } finally {
            onClient(() -> {
                for (String id : new String[] {"chat", "nick_hider", "nametags", "auto_text"}) {
                    core.activeProfile().module(id).setEnabled(false);
                }
                core.applyConfigForTest();
                MinecraftClient.getInstance().options.perspective = 0;
                MinecraftClient.getInstance().setScreen(null);
                chatHud().clear();
                return null;
            });
        }
    }

    private static void chat(final HengstCore core) throws Exception {
        onClient(() -> {
            chatHud().clear();
            core.activeProfile().module("chat").setOption("timestamps", true);
            core.activeProfile().module("chat").setEnabled(true);
            core.applyConfigForTest();
            return null;
        });
        check(onClient(() -> FeatureState.on(42)), "chat tweak on");
        onClient(() -> {
            chatHud().addMessage(new LiteralText("hengst stack line"));
            chatHud().addMessage(new LiteralText("hengst stack line"));
            return null;
        });
        int stored = onClient(() -> lines("messages").size());
        check(stored == 1, "a repeated line replaces the one before, got " + stored);
        String newest = onClient(LegacyChatGameSteps::newest);
        check(newest.matches("\\[\\d\\d:\\d\\d\\] hengst stack line \\(x2\\)"), "stacked with time stamp: " + newest);
        pass("42 stacking and time stamps");

        onClient(() -> {
            for (int i = 0; i < 150; i++) {
                chatHud().addMessage(new LiteralText("hengst history " + i));
            }
            return null;
        });
        int kept = onClient(() -> lines("messages").size());
        check(kept == 151, "history longer than the game's 100, got " + kept);
        pass("42 history " + kept);

        onClient(() -> {
            MinecraftClient.getInstance().setScreen(new ChatScreen());
            return null;
        });
        Thread.sleep(200);
        TextFieldWidget search = onClient(LegacyChatGameSteps::searchField);
        check(search != null, "search bar on the open chat");
        onClient(() -> {
            search.setText("history 14");
            LegacyChat.onQuery(core, search.getText());
            return null;
        });
        int shownLines = onClient(() -> lines("visibleMessages").size());
        // "history 14" and "history 140" to "history 149": 11 lines.
        check(shownLines == 11, "search shows only matching lines, got " + shownLines);
        onClient(() -> {
            MinecraftClient.getInstance().setScreen(null);
            return null;
        });
        check(onClient(() -> core.chatTweak().query().isEmpty()), "closing the chat clears the query");
        int all = onClient(() -> lines("visibleMessages").size());
        check(all >= 151, "all lines shown again, got " + all);
        pass("42 search bar");
    }

    private static void names(final HengstCore core) throws Exception {
        onClient(() -> {
            core.activeProfile().module("chat").setEnabled(false);
            core.activeProfile().module("nick_hider").setOption("nick", "Ghost");
            core.activeProfile().module("nick_hider").setEnabled(true);
            core.activeProfile().module("nametags").setEnabled(true);
            core.applyConfigForTest();
            return null;
        });
        final String own = onClient(LegacyChat::ownName);
        onClient(() -> {
            chatHud().addMessage(new LiteralText("<" + own + "> hi " + own));
            return null;
        });
        String newest = onClient(LegacyChatGameSteps::newest);
        check(newest.equals("<Ghost> hi Ghost"), "own name replaced in chat: " + newest);
        String tab = onClient(() -> {
            MinecraftClient mc = MinecraftClient.getInstance();
            PlayerListEntry entry = mc.getNetworkHandler().getPlayerListEntry(mc.player.getUuid());
            return entry == null ? null : mc.inGameHud.getPlayerListWidget().getPlayerName(entry);
        });
        check(tab != null && tab.contains("Ghost") && !tab.contains(own), "own name replaced in the tab list: " + tab);
        pass("47 chat and tab list");

        onClient(() -> {
            MinecraftClient.getInstance().options.perspective = 1;
            return null;
        });
        check(onClient(() -> LegacyChat.onHasLabel(MinecraftClient.getInstance().player)), "own nametag in third person");
        onClient(() -> {
            MinecraftClient.getInstance().options.perspective = 0;
            return null;
        });
        check(!onClient(() -> LegacyChat.onHasLabel(MinecraftClient.getInstance().player)),
                "no own nametag in first person");
        pass("35 own nametag (screenshot in the manual block)");
        nickHiderCost(core);
    }

    /**
     * Cost of 47 in the two places that run once per frame for the own entry: the tab list name (while the list is
     * open; the game's getPlayerName with the mixin) and the nametag text (while the own nametag is drawn; the game's
     * text as the label call builds it, then what the mixin does). 2000 calls after 2000 warm-up calls, nick hider on
     * and off; the difference per call is what the feature adds per frame. Reported only.
     */
    private static void nickHiderCost(final HengstCore core) throws Exception {
        String report = onClient(() -> {
            final MinecraftClient mc = MinecraftClient.getInstance();
            final PlayerListEntry entry = mc.getNetworkHandler().getPlayerListEntry(mc.player.getUuid());
            StringBuilder out = new StringBuilder();
            for (final boolean on : new boolean[] {true, false}) {
                core.activeProfile().module("nick_hider").setEnabled(on);
                core.applyConfigForTest();
                long[] t = perCall(() -> mc.inGameHud.getPlayerListWidget().getPlayerName(entry));
                long[] n = perCall(() -> {
                    String shown = mc.player.getName().asFormattedString();
                    return HengstLegacyMod.ENABLED && FeatureState.on(47) ? LegacyChat.onLabel(mc.player, shown)
                            : shown;
                });
                out.append(on ? "nick on" : "nick off").append(": tab ").append(t[0]).append(" B/call ")
                        .append(t[1]).append(" ns/call, nametag ").append(n[0]).append(" B/call ").append(n[1])
                        .append(" ns/call; ");
            }
            core.activeProfile().module("nick_hider").setEnabled(true);
            core.applyConfigForTest();
            return out.toString();
        });
        LOGGER.info("[hengst-gametest] COST nick hider per frame (one call each per frame): {}", report);
        pass("47 cost measured (reported, not judged)");
    }

    private static Object costSink;

    /** Bytes and nanoseconds per call over 2000 calls after 2000 warm-up calls, on the calling thread. */
    private static long[] perCall(Callable<Object> call) throws Exception {
        com.sun.management.ThreadMXBean mx =
                (com.sun.management.ThreadMXBean) java.lang.management.ManagementFactory.getThreadMXBean();
        long id = Thread.currentThread().getId();
        for (int i = 0; i < 2000; i++) {
            costSink = call.call();
        }
        long b0 = mx.getThreadAllocatedBytes(id);
        long t0 = System.nanoTime();
        for (int i = 0; i < 2000; i++) {
            costSink = call.call();
        }
        long t1 = System.nanoTime();
        long b1 = mx.getThreadAllocatedBytes(id);
        return new long[] {(b1 - b0) / 2000, (t1 - t0) / 2000};
    }

    private static void sender() throws Exception {
        check(onClient(() -> new LegacyPlatform().sendChat("hengst gametest")), "a chat message goes out with a player");
        check(!onClient(() -> new LegacyPlatform().sendChat("/time set day")), "a command is refused");
        pass("46 sender");
    }

    private static ChatHud chatHud() {
        return MinecraftClient.getInstance().inGameHud.getChatHud();
    }

    private static String newest() throws Exception {
        List<ChatHudLine> stored = lines("messages");
        return stored.isEmpty() ? "" : stored.get(0).getText().asUnformattedString();
    }

    @SuppressWarnings("unchecked")
    private static List<ChatHudLine> lines(String field) throws Exception {
        Field f = ChatHud.class.getDeclaredField(field);
        f.setAccessible(true);
        return (List<ChatHudLine>) f.get(chatHud());
    }

    /** The mod's search field: the text field of the open chat screen that is not the chat input. */
    private static TextFieldWidget searchField() throws Exception {
        Object screen = MinecraftClient.getInstance().currentScreen;
        if (!(screen instanceof ChatScreen)) {
            return null;
        }
        Field input = ChatScreen.class.getDeclaredField("chatField");
        input.setAccessible(true);
        Object chatField = input.get(screen);
        for (Field f : ChatScreen.class.getDeclaredFields()) {
            if (f.getType() == TextFieldWidget.class) {
                f.setAccessible(true);
                Object value = f.get(screen);
                if (value != null && value != chatField) {
                    return (TextFieldWidget) value;
                }
            }
        }
        return null;
    }

    private static <T> T onClient(Callable<T> task) throws Exception {
        try {
            return MinecraftClient.getInstance().execute(task).get(10, TimeUnit.SECONDS);
        } catch (java.util.concurrent.ExecutionException e) {
            Throwable cause = e.getCause();
            if (cause instanceof Exception) {
                throw (Exception) cause;
            }
            if (cause instanceof Error) {
                throw (Error) cause;
            }
            throw e;
        }
    }

    private static void pass(String step) {
        LOGGER.info("[hengst-gametest] PASS {}", step);
    }

    private static void check(boolean condition, String what) {
        if (!condition) {
            throw new AssertionError("[hengst-gametest] FAIL " + what);
        }
    }
}
