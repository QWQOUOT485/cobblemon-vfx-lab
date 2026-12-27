package irisflare;
import com.cobblemon.mod.common.entity.pokemon.PokemonEntity;
import com.cobblemon.mod.common.client.entity.PokemonClientDelegate;
import com.cobblemon.mod.common.client.render.MatrixWrapper;
import irisflare.Slide.V;

public class SyncCheck extends Check implements Emitter {
    PokemonEntity entity;
    PokemonClientDelegate client=new PokemonClientDelegate();
    Nozzle pose;
    final java.util.Set<Integer> colors=new java.util.HashSet<>();
    final double dx=.6,dz=.8,scale=1.47;
    public Nozzle nozzle(){return pose;}
    @Override public void quad(V a,V b,V c,V d,int color){
        colors.add(color);
        super.quad(a,b,c,d,color);
    }
    SyncCheck(){this(new PokemonEntity());}
    SyncCheck(PokemonEntity custom){
        entity=custom;
        entity.delegate=client;
        pose=LivePose.bind(0,entity,110,62,-97,dx,dz,scale);
        client.clip.started=.35f;
    }
    void put(String name,V v){
        MatrixWrapper wrapper=new MatrixWrapper();
        wrapper.point.field_1352=110+scale*(dx*v.x()-dz*v.z());
        wrapper.point.field_1351=62+scale*v.y();
        wrapper.point.field_1350=-97+scale*(dz*v.x()+dx*v.z());
        client.poses.put(name,wrapper);
    }
    V toLocal(double wx,double wy,double wz){
        double rx=wx-110,ry=wy-62,rz=wz+97;
        return new V((rx*dx+rz*dz)/scale,ry/scale,(rz*dx-rx*dz)/scale);
    }
    V toLocalVel(double vx,double vy,double vz){
        return new V((vx*dx+vz*dz)/scale,vy/scale,(vz*dx-vx*dz)/scale);
    }
    void step(int i){
        count=ink=light=0;
        colors.clear();
        client.seconds=i/60f;
        new Pulse(this,i/60.,9,1.58,3.5,false,new V(-4,3,8),0).play();
    }
    static java.util.Set<Integer> paletteSet(int palette){
        return java.util.Set.of(
            Inferno.tint(Inferno.INK,palette),
            Inferno.tint(Inferno.RED,palette),
            Inferno.tint(Inferno.FIRE,palette),
            Inferno.tint(Inferno.SUN,palette),
            Inferno.tint(Inferno.HOT,palette));
    }
    static void checkVariant(SyncCheck s,int expectedPalette,net.minecraft.class_2394 expectedParticle,String label){
        java.util.Set<Integer> allowed=paletteSet(expectedPalette);
        java.util.Set<Integer> seenNormal=new java.util.HashSet<>();
        boolean sawImpact=false;
        for(int i=0;i<=146;i++){
            V hinge=new V(-8+.3*Math.sin(i*.05),1.5+.4*Math.cos(i*.1),.6*Math.sin(i*.13));
            s.put("head",hinge);
            s.step(i);
            require(s.pose.palette==expectedPalette,"palette mismatch for "+label+" at "+i+": "+s.pose.palette);
            if(i<147)same(s.pose.root,hinge);
            if(i>=111 && i<=114){
                require(s.colors.contains(0xffffff) && s.colors.contains(0x030306),"impact flash preserved for "+label+" at "+i);
                for(int rgb:s.colors)require(allowed.contains(rgb)||rgb==0xffffff||rgb==0x030306,
                    "unexpected flash color 0x"+Integer.toHexString(rgb)+" for "+label+" at "+i);
                sawImpact=true;
            }else{
                for(int rgb:s.colors)require(allowed.contains(rgb),
                    "unexpected color 0x"+Integer.toHexString(rgb)+" for "+label+" at "+i);
                if(i>=100 && i<=140)seenNormal.addAll(s.colors);
            }
        }
        require(sawImpact,"missing impact frames for "+label);
        require(seenNormal.contains(Inferno.tint(Inferno.FIRE,expectedPalette)),"missing primary flame color for "+label);
        require(seenNormal.contains(Inferno.tint(Inferno.SUN,expectedPalette)),"missing mid-high flame color for "+label);
        require(s.entity.world.calls.size()>0,"missing vanilla particles for "+label);
        for(net.minecraft.class_1937.Call call:s.entity.world.calls)
            require(call.effect==expectedParticle,"wrong vanilla particle for "+label);
    }
    static void require(boolean ok,String msg){if(!ok)throw new AssertionError(msg);}
    static void same(V a,V b){require(a.sub(b).len()<1e-6,"Origin "+a+" vs "+b);}
    public static void main(String[] args){
        SyncCheck a=new SyncCheck(), b=new SyncCheck(), c=new SyncCheck(), d=new SyncCheck();
        for(int i=0;i<=246;i++){
            V hinge=new V(-8+.3*Math.sin(i*.05),1.5+.4*Math.cos(i*.1),.6*Math.sin(i*.13));
            V tip=hinge.add(.36,0,0);
            V cannon=new V(-7.95,1.4,-1.25);
            double gap=i<96?.07:i<147?.43:.03;
            a.put("mouth",hinge);a.put("special",hinge);
            a.put("jaw1",tip.add(0,gap*.5,0));a.put("jaw2",tip.add(0,-gap*.5,0));
            b.put("mouth",hinge);b.put("special",cannon);
            c.put("head",hinge);
            int before=a.entity.world.calls.size();
            a.step(i);b.step(i);c.step(i);d.step(i);
            int after=a.entity.world.calls.size();
            int added=after-before;
            if(i<96)require(a.pose.launch<0 && a.count<=56 && a.ink==0,"closed jaw at "+i);
            if(i>=97 && i<147)require(a.count>0,"open at "+i);
            if(i<147)same(a.pose.root,tip);
            if(i<147){same(b.pose.root,cannon);same(c.pose.root,hinge);}
            same(d.pose.root,new V(-8.11,1.58,0));
            require((a.ink>0 && a.light>0)==(i>=111 && i<=114),"impact "+i);
            if(i<96)require(added==0,"flame before launch at "+i);
            if(i>=111 && i<=114)require(added==0,"flame during flash at "+i);
            if(i>=172)require(added==0,"flame after end at "+i);
            require(added<=12,"too many flame particles at "+i+": "+added);
            if(i==105)require(added>=6 && added<=8,"stream count at "+i+": "+added);
            if(i==115||i==120)require(added>=9 && added<=12,"stream+impact count at "+i+": "+added);
            if(i==105||i==115||i==120){
                a.step(i);
                require(a.entity.world.calls.size()==after,"duplicate flame at "+i);
            }
            if(added>0){
                V root=a.pose.root,target=new V(0,3.5,0),delta=target.sub(root),axis=delta.unit();
                double tail=i<147?0:Inferno.smooth((3.18+(i/60.-147./60.)*1.25-3.18)/.56);
                double sumVy=0;
                for(int j=before;j<after;j++){
                    net.minecraft.class_1937.Call call=a.entity.world.calls.get(j);
                    require(call.effect==net.minecraft.class_2398.field_11240,"effect type at "+i);
                    require(Double.isFinite(call.x)&&Double.isFinite(call.y)&&Double.isFinite(call.z)
                        &&Double.isFinite(call.vx)&&Double.isFinite(call.vy)&&Double.isFinite(call.vz),"finite flame at "+i);
                    V p=a.toLocal(call.x,call.y,call.z);
                    V v=a.toLocalVel(call.vx,call.vy,call.vz);
                    double f=p.sub(root).dot(delta)/delta.dot(delta);
                    double radial=p.sub(root.add(delta.mul(f))).len();
                    require(v.len()>.01 && v.len()<.2,"flame velocity at "+i+": "+v.len());
                    sumVy+=v.y();
                    if(i<111){
                        require(f>=.19 && f<=.92,"stream f at "+i+": "+f);
                        require(radial<1.2,"stream radius at "+i+": "+radial);
                        double down=v.dot(axis);
                        require(down>=.025 && down<=.080,"stream downrange vel at "+i+": "+down);
                        require(v.y()>-.03,"stream vertical vel at "+i+": "+v.y());
                    }else{
                        boolean inStream=f>=Math.max(.19,tail-.02) && f<=.92 && radial<1.5;
                        boolean inImpact=p.sub(target).len()<1.6;
                        require(inStream||inImpact,"post-flash flame region at "+i+" f="+f+" tail="+tail+" radial="+radial);
                    }
                }
                if(i<111)require(sumVy>0,"stream net buoyancy at "+i+": "+sumVy);
            }
            if(i==246)require(a.count+b.count+c.count+d.count==0,"end");
        }
        require(Math.abs(a.pose.release-147./60)<1e-6,"release");
        require(Math.abs(b.pose.launch-1.60)<.02 && Math.abs(c.pose.launch-1.60)<.02,"fallback");
        require(LivePose.bind(1,a.entity,0,0,0,1,0,1)==null,"unrelated");
        require(a.entity.world.calls.size()>100 && b.entity.world.calls.size()>0
            && c.entity.world.calls.size()>0 && d.entity.world.calls.size()>0,"missing flame emissions");
        SyncCheck bad=new SyncCheck();
        bad.entity.world=null;
        for(int i=0;i<=105;i++)bad.step(i);
        require(((LivePose)bad.pose).flameWarned,"null world should disable flame");
        require(new Nozzle().palette==0,"default nozzle palette");
        require(Inferno.tint(0xffffff,1)==0xffffff && Inferno.tint(0x030306,1)==0x030306,"X flash exact");
        require(Inferno.tint(0xffffff,2)==0xffffff && Inferno.tint(0x030306,2)==0x030306,"Y flash exact");
        require(Inferno.tint(0x123456,1)==0x123456 && Inferno.tint(0x123456,2)==0x123456,"non-palette untouched");
        require(paletteSet(0).size()==5 && paletteSet(1).size()==5 && paletteSet(2).size()==5,"5 colors per palette");
        SyncCheck megaX=new SyncCheck();
        megaX.entity.species.name="charizard";
        megaX.entity.aspects.add("mega_x");
        checkVariant(megaX,1,net.minecraft.class_2398.field_22246,"mega_x");
        SyncCheck megaY=new SyncCheck();
        megaY.entity.species.name="CHARIZARD";
        megaY.entity.aspects.add("mega_y");
        checkVariant(megaY,2,net.minecraft.class_2398.field_11240,"mega_y");
        SyncCheck plainCharizard=new SyncCheck();
        plainCharizard.entity.species.name="Charizard";
        checkVariant(plainCharizard,0,net.minecraft.class_2398.field_11240,"charizard");
        SyncCheck otherX=new SyncCheck();
        otherX.entity.species.name="Pikachu";
        otherX.entity.aspects.add("mega_x");
        checkVariant(otherX,0,net.minecraft.class_2398.field_11240,"nonCharizard_mega_x");
        SyncCheck otherY=new SyncCheck();
        otherY.entity.species.name="Blastoise";
        otherY.entity.aspects.add("mega_y");
        checkVariant(otherY,0,net.minecraft.class_2398.field_11240,"nonCharizard_mega_y");
        SyncCheck badSpecies=new SyncCheck(new PokemonEntity(){
            @Override public com.cobblemon.mod.common.pokemon.Species getExposedSpecies(){
                throw new NoSuchMethodError("missing species");
            }
        });
        badSpecies.entity.aspects.add("mega_x");
        checkVariant(badSpecies,0,net.minecraft.class_2398.field_11240,"badSpecies");
        require(((LivePose)badSpecies.pose).paletteWarned,"badSpecies should warn once");
        SyncCheck badAspects=new SyncCheck(new PokemonEntity(){
            @Override public java.util.Set<String> getAspects(){
                throw new IllegalStateException("missing aspects");
            }
        });
        badAspects.entity.species.name="Charizard";
        checkVariant(badAspects,0,net.minecraft.class_2398.field_11240,"badAspects");
        require(((LivePose)badAspects.pose).paletteWarned,"badAspects should warn once");
        System.out.println("Live pose fixtures: moving jaw, separate port, head, missing, rotated + scaled, concurrent, closure, flame particles ("+a.entity.world.calls.size()+" calls), palettes (normal/X/Y/nonCharizard/fallback) OK");
    }
}
