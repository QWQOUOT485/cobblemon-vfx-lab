package irisflare;

import com.cobblemon.mod.common.entity.pokemon.PokemonEntity;
import com.cobblemon.mod.common.client.entity.PokemonClientDelegate;
import com.cobblemon.mod.common.client.render.MatrixWrapper;
import irisflare.Slide.V;
import java.util.Map;
import java.util.Set;

/** Minecraft 1.21.1 intermediary + Cobblemon 1.8.4. Read after entity rendering. */
final class VfxLivePose extends VfxNozzle {
    final PokemonEntity source;
    final double x,y,z,dx,dz,size;
    boolean warned, flameWarned, paletteWarned;
    VfxLivePose(PokemonEntity source,double x,double y,double z,double dx,double dz,double size){
        this.source=source;
        this.x=x;this.y=y;this.z=z;this.dx=dx;this.dz=dz;this.size=size;
    }
    static VfxNozzle bind(int kind,PokemonEntity caster,double x,double y,double z,double dx,double dz,double size){
        return kind==0 && caster!=null && size>0 ? new VfxLivePose(caster,x,y,z,dx,dz,size) : null;
    }
    V local(Map<String,MatrixWrapper> poses,String key){
        MatrixWrapper m=poses.get(key);
        if(m==null)return null;
        var point=m.getOrigin();
        double a=point.field_1352-x,b=point.field_1351-y,c=point.field_1350-z;
        V result=new V((a*dx+c*dz)/size,b/size,(c*dx-a*dz)/size);
        return result.len()<128?result:null;
    }
    @Override void flame(V pos,V vel){
        if(flameWarned)return;
        double wx=x+size*(dx*pos.x()-dz*pos.z());
        double wy=y+size*pos.y();
        double wz=z+size*(dz*pos.x()+dx*pos.z());
        double vx=size*(dx*vel.x()-dz*vel.z());
        double vy=size*vel.y();
        double vz=size*(dz*vel.x()+dx*vel.z());
        if(!Double.isFinite(wx)||!Double.isFinite(wy)||!Double.isFinite(wz)
            ||!Double.isFinite(vx)||!Double.isFinite(vy)||!Double.isFinite(vz)){
            System.err.println("[Inferno] Flame particle unavailable, stopping");
            flameWarned=true;
            return;
        }
        try{
            var particle=palette==1?net.minecraft.class_2398.field_22246:net.minecraft.class_2398.field_11240;
            source.method_37908().method_8406(particle,wx,wy,wz,vx,vy,vz);
        }catch(RuntimeException|LinkageError e){
            System.err.println("[Inferno] Flame particle unavailable, stopping: "+e);
            flameWarned=true;
        }
    }
    @Override void read(double now){
        mouth=upper=lower=special=head=null;
        action=-1;
        palette=0;
        try{
            var species=source.getExposedSpecies();
            Set<String> aspects=source.getAspects();
            if(species!=null && aspects!=null && "Charizard".equalsIgnoreCase(species.getName())){
                if(aspects.contains("mega_x"))palette=1;
                else if(aspects.contains("mega_y"))palette=2;
            }
        }catch(RuntimeException|LinkageError e){
            palette=0;
            if(!paletteWarned){
                System.err.println("[Inferno] Palette unavailable, using default: "+e);
                paletteWarned=true;
            }
        }
        try{
            if(!(source.getDelegate() instanceof PokemonClientDelegate pose))return;
            var poses=pose.getLocatorStates();
            mouth=local(poses,"mouth");
            special=local(poses,"special");
            upper=local(poses,"jaw1");
            lower=local(poses,"jaw2");
            head=local(poses,"head");
            var clip=pose.getPrimaryAnimation();
            if(clip!=null && !clip.isTransition()){
                double age=pose.getAnimationSeconds()-clip.getStarted();
                if(age>=0 && age<=now+.10 && clip.getDuration()>.25){
                    action=age;
                    duration=clip.getDuration();
                }
            }
        }catch(RuntimeException|LinkageError e){
            if(!warned){
                System.err.println("[Inferno] Locator unavailable, using fallback: "+e);
                warned=true;
            }
        }
    }
}
