package com.cobblemonvfx.cinema.mixin;

import com.cobblemonvfx.cinema.Scene;
import com.cobblemonvfx.cinema.Studio;
import net.minecraft.class_310;
import net.minecraft.class_327;
import net.minecraft.class_332;
import net.minecraft.class_9779;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(value=net.minecraft.class_329.class,remap=false)
public abstract class HudMixin {
  @Inject(method="method_1753(Lnet/minecraft/class_332;Lnet/minecraft/class_9779;)V",at=@At("HEAD"),cancellable=true,require=1,remap=false)
  private void cobblemonvfx$renderHud(class_332 context, class_9779 tick, CallbackInfo ci) {
    if (Studio.active()) { ci.cancel(); Studio.hud(context,tick); return; }
    boolean locked = Scene.locked();
    double t = Math.clamp(Scene.bars(), 0.0, 1.0);
    if (!locked && t <= 0.0) return;
    if (locked) ci.cancel();
    class_310 mc = class_310.method_1551();
    if (mc.field_1690.field_1842 || t <= 0.0) return;
    int w = context.method_51421(), h = context.method_51443();
    int bar = (int) Math.round(h * 0.065 * t);
    if (bar <= 0) return;
    context.method_25294(0, 0, w, bar, 0xff000000);
    context.method_25294(0, h - bar, w, h, 0xff000000);
    int a = (int) Math.round(0xb8 * t);
    if (locked && Scene.hint() && bar >= 10 && a > 8 && mc.field_1772 != null) {
      class_327 tr = mc.field_1772;
      String s = "退格鍵  跳過動畫";
      int tw = tr.method_1727(s);
      int cx = Math.max(tw / 2 + 4, w - 10 - tw / 2);
      context.method_25300(tr, s, cx, h - bar + (bar - 8) / 2, (a << 24) | 0xe6e6e6);
    }
  }
}
