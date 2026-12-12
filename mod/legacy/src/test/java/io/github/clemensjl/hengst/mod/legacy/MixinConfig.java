package io.github.clemensjl.hengst.mod.legacy;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.lang.annotation.Annotation;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Reads the mod's mixin config and the injector annotations of its mixin classes, for the tests. */
final class MixinConfig {
    private MixinConfig() {}

    /** The "client" list of hengst.mixins.json, in file order. */
    static List<String> clientMixins() throws Exception {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (InputStream in = MixinConfig.class.getClassLoader().getResourceAsStream("hengst.mixins.json")) {
            assertNotNull(in, "hengst.mixins.json on the test classpath");
            byte[] buffer = new byte[4096];
            for (int n; (n = in.read(buffer)) > 0; ) {
                bytes.write(buffer, 0, n);
            }
        }
        String json = new String(bytes.toByteArray(), StandardCharsets.UTF_8);
        Matcher list = Pattern.compile("\"client\"\\s*:\\s*\\[([^\\]]*)\\]").matcher(json);
        assertTrue(list.find(), "client list");
        List<String> names = new ArrayList<>();
        Matcher name = Pattern.compile("\"([^\"]+)\"").matcher(list.group(1));
        while (name.find()) {
            names.add(name.group(1));
        }
        return names;
    }

    /**
     * Every listed mixin class has at least one injector, and every injector (Mixin's own and MixinExtras') sets
     * {@code require = 1} itself, so a wrong target fails at load instead of silently doing nothing.
     */
    static void assertEveryInjectorRequiresOne(String mixinPackage) throws Exception {
        for (String simpleName : clientMixins()) {
            Class<?> mixin = Class.forName(mixinPackage + "." + simpleName, false, MixinConfig.class.getClassLoader());
            if (mixin.isInterface()) { // an accessor mixin: only @Accessor methods, which fail at load when wrong
                for (Method m : mixin.getDeclaredMethods()) {
                    assertNotNull(m.getAnnotation(org.spongepowered.asm.mixin.gen.Accessor.class),
                            simpleName + "." + m.getName() + " is an @Accessor");
                }
                assertTrue(mixin.getDeclaredMethods().length > 0, simpleName + " has accessors");
                continue;
            }
            int injectors = 0;
            for (Method m : mixin.getDeclaredMethods()) {
                for (Annotation a : m.getDeclaredAnnotations()) {
                    String pkg = a.annotationType().getPackage().getName();
                    if (!pkg.startsWith("org.spongepowered.asm.mixin.injection")
                            && !pkg.startsWith("com.llamalad7.mixinextras.injector")) {
                        continue;
                    }
                    injectors++;
                    Object require = a.annotationType().getMethod("require").invoke(a);
                    assertEquals(1, require, simpleName + "." + m.getName() + " @"
                            + a.annotationType().getSimpleName() + " require");
                }
            }
            assertTrue(injectors > 0, simpleName + " has injectors");
        }
    }
}
