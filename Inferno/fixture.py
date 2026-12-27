"""Small compile/test doubles. None are packaged in the mod."""
from pathlib import Path

def fixtures(folder):
    cb = "com.cobblemon.mod.common."
    anim = cb+"client.render.models.blockbench.animation.PrimaryAnimation"
    matrix = cb+"client.render.MatrixWrapper"
    delegate = cb+"api.entity.PokemonSideDelegate"
    species = cb+"pokemon.Species"
    sources = {
        "net.minecraft.class_243": "public class class_243 {public double field_1352, field_1351, field_1350;}",
        "net.minecraft.class_2394": "public interface class_2394 {}",
        "net.minecraft.class_2400": "public class class_2400 implements class_2394 {}",
        "net.minecraft.class_2398": "public class class_2398 {public static final class_2400 field_11240=new class_2400();public static final class_2400 field_22246=new class_2400();}",
        "net.minecraft.class_1937": """public class class_1937 {
            public static final class Call {
                public final class_2394 effect;
                public final double x,y,z,vx,vy,vz;
                Call(class_2394 effect,double x,double y,double z,double vx,double vy,double vz){
                    this.effect=effect;this.x=x;this.y=y;this.z=z;this.vx=vx;this.vy=vy;this.vz=vz;
                }
            }
            public final java.util.List<Call> calls=new java.util.ArrayList<>();
            public void method_8406(class_2394 effect,double x,double y,double z,double vx,double vy,double vz){
                calls.add(new Call(effect,x,y,z,vx,vy,vz));
            }
        }""",
        matrix: """public class MatrixWrapper {
            public net.minecraft.class_243 point = new net.minecraft.class_243();
            public net.minecraft.class_243 getOrigin(){return point;}
        }""",
        anim: """public class PrimaryAnimation {
            public float started;
            public float getStarted(){return started;}
            public float getDuration(){return 3;}
            public boolean isTransition(){return false;}
        }""",
        delegate: "public interface PokemonSideDelegate {}",
        species: """public class Species {
            public String name="";
            public String getName(){return name;}
        }""",
        cb+"entity.pokemon.PokemonEntity": """public class PokemonEntity {
            public DELEGATE delegate;
            public SPECIES species=new SPECIES();
            public java.util.Set<String> aspects=new java.util.HashSet<>();
            public net.minecraft.class_1937 world=new net.minecraft.class_1937();
            public DELEGATE getDelegate(){return delegate;}
            public SPECIES getExposedSpecies(){return species;}
            public java.util.Set<String> getAspects(){return aspects;}
            public net.minecraft.class_1937 method_37908(){return world;}
        }""",
        cb+"client.entity.PokemonClientDelegate": """public class PokemonClientDelegate implements DELEGATE {
            public float seconds;
            public final java.util.Map<String,MATRIX> poses=new java.util.HashMap<>();
            public java.util.Map<String,MATRIX> getLocatorStates(){return poses;}
            public ANIM clip=new ANIM();
            public ANIM getPrimaryAnimation(){return clip;}
            public float getAnimationSeconds(){return seconds;}
        }"""
    }
    paths=[]
    for name, source in sources.items():
        pkg, _, cls=name.rpartition(".")
        path=Path(folder)/(cls+".java")
        path.write_text("package "+pkg+";\n"+source.replace("DELEGATE",delegate).replace("MATRIX",matrix).replace("ANIM",anim).replace("SPECIES",species),encoding="utf8")
        paths.append(path)
    return paths
