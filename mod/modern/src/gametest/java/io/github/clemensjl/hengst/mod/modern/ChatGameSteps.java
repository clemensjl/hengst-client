package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import java.lang.reflect.Field;
import java.util.List;
import net.fabricmc.fabric.api.client.gametest.v1.context.ClientGameTestContext;
import net.fabricmc.fabric.api.client.gametest.v1.context.TestSingleplayerContext;
import net.minecraft.client.CameraType;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * M6 in a single-player world: chat (42), nick hider (47), own nametag (35) and the sender of auto text (46). Prepared,
 * not yet run in the game. AutoGG needs a server host and a trigger line from it: that part is a step of the manual
 * test on a local test server (docs), not of this class.
 */
final class ChatGameSteps {
    private static final Logger LOGGER = LoggerFactory.getLogger("hengst-gametest");

    private ChatGameSteps() {}

    static void run(ClientGameTestContext ctx, TestSingleplayerContext world, HengstCore core) {
        try {
            chat(ctx, core);
            names(ctx, core);
            sender(ctx);
        } finally {
            ctx.runOnClient(mc -> {
                for (String id : new String[] {"chat", "nick_hider", "nametags", "auto_text"}) {
                    core.activeProfile().module(id).setEnabled(false);
                }
                core.applyConfigForTest();
                mc.options.setCameraType(CameraType.FIRST_PERSON);
                ModernChat.chatOf(mc).clearMessages(false);
            });
        }
    }

    private static void chat(ClientGameTestContext ctx, HengstCore core) {
        ctx.runOnClient(mc -> {
            ModernChat.chatOf(mc).clearMessages(false);
            core.activeProfile().module("chat").setOption("timestamps", true);
            core.activeProfile().module("chat").setEnabled(true);
            core.applyConfigForTest();
        });
        check(ctx.computeOnClient(mc -> FeatureState.on(42)), "chat tweak on");
        ctx.runOnClient(mc -> {
            addLine(mc, "hengst stack line");
            addLine(mc, "hengst stack line");
        });
        int stored = ctx.computeOnClient(mc -> list(mc, "allMessages").size());
        check(stored == 1, "a repeated line replaces the one before, got " + stored);
        String newest = ctx.computeOnClient(ChatGameSteps::newest);
        check(newest.matches("\\[\\d\\d:\\d\\d\\] hengst stack line \\(x2\\)"), "stacked with time stamp: " + newest);
        pass("42 stacking and time stamps");

        ctx.runOnClient(mc -> {
            for (int i = 0; i < 150; i++) {
                addLine(mc, "hengst history " + i);
            }
        });
        int kept = ctx.computeOnClient(mc -> list(mc, "allMessages").size());
        check(kept == 151, "history longer than the game's 100, got " + kept);
        pass("42 history " + kept);

        ctx.setScreen(() -> new ChatScreen("", false));
        ctx.waitForScreen(ChatScreen.class);
        EditBox search = ctx.computeOnClient(mc -> {
            Screen screen = ModernPlatform.currentScreen(mc);
            Object input = chatInput(screen);
            for (Object child : screen.children()) {
                if (child instanceof EditBox && child != input) {
                    return (EditBox) child;
                }
            }
            return null;
        });
        check(search != null, "search bar on the open chat");
        ctx.runOnClient(mc -> search.setValue("history 14"));
        int shownLines = ctx.computeOnClient(mc -> list(mc, "trimmedMessages").size());
        // "history 14" and "history 140" to "history 149": 11 lines.
        check(shownLines == 11, "search shows only matching lines, got " + shownLines);
        ctx.setScreen(() -> null);
        ctx.waitForScreen(null);
        check(ctx.computeOnClient(mc -> core.chatTweak().query().isEmpty()), "closing the chat clears the query");
        int all = ctx.computeOnClient(mc -> list(mc, "trimmedMessages").size());
        check(all >= 151, "all lines shown again, got " + all);
        pass("42 search bar");
    }

    private static void names(ClientGameTestContext ctx, HengstCore core) {
        ctx.runOnClient(mc -> {
            core.activeProfile().module("chat").setEnabled(false);
            core.activeProfile().module("nick_hider").setOption("nick", "Ghost");
            core.activeProfile().module("nick_hider").setEnabled(true);
            core.activeProfile().module("nametags").setEnabled(true);
            core.applyConfigForTest();
        });
        String own = ctx.computeOnClient(mc -> mc.getUser().getName());
        ctx.runOnClient(mc -> addLine(mc, "<" + own + "> hi " + own));
        String newest = ctx.computeOnClient(ChatGameSteps::newest);
        check(newest.equals("<Ghost> hi Ghost"), "own name replaced in chat: " + newest);
        String tab = ctx.computeOnClient(mc -> {
            PlayerInfo info = mc.getConnection().getPlayerInfo(mc.player.getUUID());
            return info == null ? null : tabList(mc).getNameForDisplay(info).getString();
        });
        check("Ghost".equals(tab), "own name replaced in the tab list: " + tab);
        pass("47 chat and tab list");

        ctx.runOnClient(mc -> mc.options.setCameraType(CameraType.THIRD_PERSON_BACK));
        ctx.waitTicks(2);
        check(ctx.computeOnClient(mc -> ModernChat.onShouldShowName(mc.player)), "own nametag in third person");
        ctx.runOnClient(mc -> mc.options.setCameraType(CameraType.FIRST_PERSON));
        ctx.waitTicks(2);
        check(!ctx.computeOnClient(mc -> ModernChat.onShouldShowName(mc.player)), "no own nametag in first person");
        pass("35 own nametag (screenshot in the manual block)");
    }

    private static void sender(ClientGameTestContext ctx) {
        check(ctx.computeOnClient(mc -> new ModernPlatform().sendChat("hengst gametest")),
                "a chat message goes out with a connection");
        pass("46 sender");
    }

    private static void addLine(Minecraft mc, String text) {
        //? if >=26.1 {
        ModernChat.chatOf(mc).addClientSystemMessage(Component.literal(text));
        //?} else {
        /*ModernChat.chatOf(mc).addMessage(Component.literal(text));
        *///?}
    }

    private static PlayerTabOverlay tabList(Minecraft mc) {
        //? if >=26.1 {
        return mc.gui.hud.getTabList();
        //?} else {
        /*return mc.gui.getTabList();
        *///?}
    }

    private static String newest(Minecraft mc) {
        List<?> stored = list(mc, "allMessages");
        return stored.isEmpty() ? "" : content(stored.get(0)).getString();
    }

    private static Component content(Object guiMessage) {
        try {
            return (Component) guiMessage.getClass().getMethod("content").invoke(guiMessage);
        } catch (ReflectiveOperationException e) {
            throw new AssertionError(e);
        }
    }

    private static List<?> list(Minecraft mc, String field) {
        try {
            Field f = ChatComponent.class.getDeclaredField(field);
            f.setAccessible(true);
            return (List<?>) f.get(ModernChat.chatOf(mc));
        } catch (ReflectiveOperationException e) {
            throw new AssertionError(e);
        }
    }

    private static Object chatInput(Screen screen) {
        try {
            Field f = ChatScreen.class.getDeclaredField("input");
            f.setAccessible(true);
            return f.get(screen);
        } catch (ReflectiveOperationException e) {
            throw new AssertionError(e);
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
