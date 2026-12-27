package com.cobblemonvfx;

import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.fabric.api.resource.ResourceManagerHelper;
import net.fabricmc.fabric.api.resource.ResourcePackActivationType;
import net.fabricmc.loader.api.FabricLoader;
import net.fabricmc.loader.api.ModContainer;
import net.minecraft.class_2960;

public final class EvolutionVfxClient implements ClientModInitializer {
    private static final String MOD_ID = "cobblemon_evolution_vfx";
    private static final String PACK_NAME = "evolution_vfx";

    @Override
    public void onInitializeClient() {
        ModContainer container = FabricLoader.getInstance()
            .getModContainer(MOD_ID)
            .orElseThrow(() -> new IllegalStateException("Missing mod container: " + MOD_ID));
        class_2960 packId = class_2960.method_60655(MOD_ID, PACK_NAME);
        if (!ResourceManagerHelper.registerBuiltinResourcePack(
            packId,
            container,
            ResourcePackActivationType.ALWAYS_ENABLED
        )) {
            throw new IllegalStateException("Missing built-in resource pack: " + MOD_ID + ":" + PACK_NAME);
        }
    }
}
