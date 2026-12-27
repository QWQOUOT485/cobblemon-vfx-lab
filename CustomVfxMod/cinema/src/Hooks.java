package com.cobblemonvfx.cinema.mixin;

import com.cobblemon.mod.common.api.pokemon.evolution.EvolutionDisplay;
import com.cobblemon.mod.common.client.net.animation.PlayPosableAnimationHandler;
import com.cobblemon.mod.common.client.particle.ParticleStorm;
import com.cobblemon.mod.common.net.messages.client.animation.PlayPosableAnimationPacket;
import com.cobblemon.mod.common.pokemon.Pokemon;
import com.cobblemon.mod.common.pokemon.evolution.controller.ClientEvolutionController;
import com.cobblemonvfx.cinema.Scene;
import com.cobblemonvfx.cinema.Studio;
import net.minecraft.class_1297;
import net.minecraft.class_1922;
import net.minecraft.class_310;
import net.minecraft.class_4184;
import net.minecraft.class_757;
import net.minecraft.class_9779;
import org.joml.Matrix4f;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(value = ClientEvolutionController.class, remap = false)
abstract class RequestMixin {
    @Shadow(remap = false)
    @Final
    private Pokemon pokemon;

    @Inject(
            method = "start(Lcom/cobblemon/mod/common/api/pokemon/evolution/EvolutionDisplay;)V",
            at = @At(value = "HEAD", remap = false),
            remap = false,
            require = 1
    )
    private void onStart(EvolutionDisplay display, CallbackInfo ci) {
        Scene.request(this.pokemon, display);
    }
}

@Mixin(value = PlayPosableAnimationHandler.class, remap = false)
abstract class AnimationMixin {
    @Inject(
            method = "handle(Lcom/cobblemon/mod/common/net/messages/client/animation/PlayPosableAnimationPacket;Lnet/minecraft/class_310;)V",
            at = @At(
                    value = "INVOKE",
                    target = "Lcom/cobblemon/mod/common/client/render/models/blockbench/PosableState;addFirstAnimation(Ljava/util/Set;)V",
                    shift = At.Shift.BEFORE,
                    remap = false
            ),
            remap = false,
            require = 1
    )
    private void onAnimation(PlayPosableAnimationPacket packet, class_310 client, CallbackInfo ci) {
        Scene.animation(packet.getEntityId(), packet.getAnimation());
    }
}

@Mixin(value = ParticleStorm.class, remap = false)
abstract class RootMixin {
    @org.spongepowered.asm.mixin.Mutable
    @Final
    @Shadow(remap = false)
    private com.cobblemon.mod.common.client.render.MatrixWrapper emitterSpaceMatrix;

    @Inject(method = "spawn()V", at = @At("HEAD"), remap = false)
    private void onSpawn(CallbackInfo ci) {
        if (!Scene.pending()) {
            return;
        }
        ParticleStorm storm = (ParticleStorm) (Object) this;
        Scene.root(storm);
        if (Scene.levelRing(storm)) {
            com.cobblemon.mod.common.client.render.MatrixWrapper old = this.emitterSpaceMatrix;
            if (old != null) {
                var origin = old.getOrigin();
                if (origin != null) {
                    com.cobblemon.mod.common.client.render.MatrixWrapper level = new com.cobblemon.mod.common.client.render.MatrixWrapper();
                    level.setPosition(origin);
                    level.setMatrix(new org.joml.Matrix4f());
                    this.emitterSpaceMatrix = level;
                    if (Boolean.getBoolean("pearl.lab")) {
                        System.out.println("[pearl.lab] levelRing " + storm.getEffect().getId() + " y=" + level.getOrigin().method_10214());
                    }
                }
            }
        }
    }

    @Inject(method = "spawn()V", at = @At("RETURN"), remap = false)
    private void pearl$onSpawn(CallbackInfo ci) {
        Scene.shell((ParticleStorm) (Object) this);
    }
}

@Mixin(value = class_310.class, remap = false)
abstract class TickMixin {
    @Inject(
            method = "method_1574()V",
            at = @At(value = "HEAD", remap = false),
            remap = false,
            require = 1
    )
    private void onTick(CallbackInfo ci) {
        Scene.tick();
    }

    @Inject(
            method = "method_1508()V",
            at = @At(value = "HEAD", remap = false),
            cancellable = true,
            remap = false,
            require = 1
    )
    private void onInput(CallbackInfo ci) {
        if (Scene.locked() || Studio.active()) {
            ci.cancel();
        }
    }
}

@Mixin(value = class_4184.class, remap = false)
abstract class CameraMixin {
    @Shadow(remap = false)
    protected abstract void method_19327(double x, double y, double z);

    @Shadow(remap = false)
    protected abstract void method_19325(float yaw, float pitch);

    @Inject(
            method = "method_19321(Lnet/minecraft/class_1922;Lnet/minecraft/class_1297;ZZF)V",
            at = @At(value = "TAIL", remap = false),
            remap = false,
            require = 1
    )
    private void onCamera(
            class_1922 area,
            class_1297 focusedEntity,
            boolean thirdPerson,
            boolean inverseView,
            float partial,
            CallbackInfo ci
    ) {
        class_4184 camera = (class_4184) (Object) this;
        double[] p = Scene.camera(camera, partial);
        if (p != null) {
            this.method_19327(p[0], p[1], p[2]);
            this.method_19325((float) p[3], (float) p[4]);
        }
    }
}

@Mixin(value = class_757.class, remap = false)
abstract class RenderMixin {
    @Inject(
            method = "method_3192(Lnet/minecraft/class_9779;Z)V",
            at = @At(value = "HEAD", remap = false),
            remap = false,
            require = 1
    )
    private void onFrame(class_9779 tickCounter, boolean tick, CallbackInfo ci) {
        Scene.frame();
    }

    @Inject(
            method = "method_3192(Lnet/minecraft/class_9779;Z)V",
            at = @At(
                    value = "INVOKE",
                    target = "Lnet/minecraft/class_757;method_3188(Lnet/minecraft/class_9779;)V",
                    shift = At.Shift.AFTER,
                    remap = false
            ),
            remap = false,
            require = 1
    )
    private void onDraw(class_9779 tickCounter, boolean tick, CallbackInfo ci) {
        Scene.draw();
    }

    @Inject(
            method = "method_3172(Lnet/minecraft/class_4184;FLorg/joml/Matrix4f;)V",
            at = @At(value = "HEAD", remap = false),
            cancellable = true,
            remap = false,
            require = 1
    )
    private void onHand(class_4184 camera, float tickDelta, Matrix4f matrix, CallbackInfo ci) {
        if (Scene.locked() || Studio.active()) {
            ci.cancel();
        }
    }
}

@Mixin(value = net.minecraft.class_743.class, remap = false)
class MovementMixin {
    @Inject(method = "method_3129(ZF)V", at = @At("TAIL"), remap = false, require = 1)
    private void cobblemonvfx$lock(boolean slowDown, float slowDownFactor, CallbackInfo ci) {
        if (Scene.locked() || Studio.active()) {
            net.minecraft.class_744 input = (net.minecraft.class_744) (Object) this;
            input.field_3907 = 0.0F;
            input.field_3905 = 0.0F;
            input.field_3910 = false;
            input.field_3908 = false;
            input.field_3909 = false;
            input.field_3903 = false;
            input.field_3904 = false;
            input.field_3906 = false;
        }
    }
}

@Mixin(value = class_310.class, remap = false)
class ReloadMixin {
    @Inject(method = "method_1521()Ljava/util/concurrent/CompletableFuture;", at = @At("HEAD"), cancellable = false, remap = false, require = 0)
    private void cobblemonvfx$reload(org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable<java.util.concurrent.CompletableFuture<Void>> cir) {
        Scene.reload();
    }
}

@Mixin(value = net.minecraft.class_1308.class, remap = false)
abstract class EvolutionStrideMixin {
    @org.spongepowered.asm.mixin.Unique
    private int pearlStrideLogTicks;

    @Inject(method = "method_6023()V", at = @At("TAIL"), remap = false, require = 1)
    private void pearlStopEvolutionStride(CallbackInfo ci) {
        if (!((Object) this instanceof com.cobblemon.mod.common.entity.pokemon.PokemonEntity mon)
                || !Scene.stillTarget(mon)
                || !mon.isEvolving()
                || !mon.method_24828()
                || mon.method_5765()
                || mon.method_5782()
                || mon.method_5799()) {
            return; // skip airborne, passengers, carrying riders and water
        }

        mon.method_5942().method_6340();
        mon.method_5930(0f);
        mon.method_5938(0f);
        mon.method_6100(false);

        if (Boolean.getBoolean("pearl.lab")) {
            if (this.pearlStrideLogTicks == 0) {
                System.out.println("[pearl.lab] AI travel held");
            }
            this.pearlStrideLogTicks = (this.pearlStrideLogTicks + 1) % 20;
        }
    }
}

@Mixin(value = com.cobblemon.mod.common.client.render.models.blockbench.PosableModel.class, remap = false)
abstract class EvolutionPoseMixin {
    @org.spongepowered.asm.mixin.injection.Redirect(
            method = "validatePose(Lcom/cobblemon/mod/common/entity/PosableEntity;Lcom/cobblemon/mod/common/client/render/models/blockbench/PosableState;)Lcom/cobblemon/mod/common/client/render/models/blockbench/pose/Pose;",
            at = @At(
                    value = "INVOKE",
                    target = "Lcom/cobblemon/mod/common/entity/PosableEntity;getCurrentPoseType()Lcom/cobblemon/mod/common/entity/PoseType;"
            ),
            remap = false,
            require = 1
    )
    private com.cobblemon.mod.common.entity.PoseType pearlVisualStandPose(
            com.cobblemon.mod.common.entity.PosableEntity entity
    ) {
        com.cobblemon.mod.common.entity.PoseType poseType = entity.getCurrentPoseType();
        if (poseType == com.cobblemon.mod.common.entity.PoseType.WALK
                && entity instanceof com.cobblemon.mod.common.entity.pokemon.PokemonEntity mon
                && Scene.visualStand(mon)) {
            return com.cobblemon.mod.common.entity.PoseType.STAND;
        }
        return poseType;
    }
}
