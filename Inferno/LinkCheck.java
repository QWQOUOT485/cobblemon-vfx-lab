import java.nio.file.*;
import java.net.*;
import java.util.*;
import org.objectweb.asm.*;
import static org.objectweb.asm.Opcodes.*;

public class LinkCheck {
    static Map<String,Set<String>> members=new HashMap<>();
    static Map<String,String> parents=new HashMap<>();
    static URLClassLoader loader;
    static boolean exists(String owner,String sig){
        if(owner==null)return false;
        if(!members.containsKey(owner)){
            Set<String> set=new HashSet<>();
            try(var stream=loader.getResourceAsStream(owner+".class")){
                ClassReader c=new ClassReader(stream);
                parents.put(owner,c.getSuperName());
                c.accept(new ClassVisitor(ASM9){
                    public FieldVisitor visitField(int a,String n,String d,String s,Object v){set.add(n+d);return null;}
                    public MethodVisitor visitMethod(int a,String n,String d,String s,String[] ex){set.add(n+d);return null;}
                },ClassReader.SKIP_CODE);
            }catch(Exception e){throw new IllegalStateException(owner,e);}
            members.put(owner,set);
        }
        return members.get(owner).contains(sig)||exists(parents.get(owner),sig);
    }
    public static void main(String[] args)throws Exception{
        Path g=Path.of(System.getenv("GM"));
        List<URL> jars=new ArrayList<>();
        jars.add(Path.of(args[0]).toUri().toURL());
        for(String dir:List.of(".fabric/remappedJars","mods")){
            try(var paths=Files.walk(g.resolve(dir))){
                for(Path p:paths.filter(p->p.toString().endsWith(".jar")).toList()){
                    if(dir.equals("mods")&&!p.toString().contains("Cobblemon-fabric-1.8.4"))continue;
                    jars.add(p.toUri().toURL());
                }
            }
        }
        loader=new URLClassLoader(jars.toArray(new URL[0]));
        Set<String> checked=new TreeSet<>();
        for(String name:List.of("Iris$Shot","Iris$Brush","Pulse","LivePose","Nozzle","Inferno")){
            try(var s=loader.getResourceAsStream("irisflare/"+name+".class")){
                new ClassReader(s).accept(new ClassVisitor(ASM9){
                    public MethodVisitor visitMethod(int a,String n,String d,String sig,String[] ex){
                        return new MethodVisitor(ASM9){
                            void check(String o,String m,String t){
                                if(!(o.startsWith("com/cobblemon/")||o.startsWith("net/minecraft/")||o.startsWith("irisflare/")))return;
                                if(!exists(o,m+t))throw new AssertionError(o+"."+m+t);
                                checked.add(o+"."+m+t);
                            }
                            public void visitFieldInsn(int op,String o,String m,String t){check(o,m,t);}
                            public void visitMethodInsn(int op,String o,String m,String t,boolean itf){check(o,m,t);}
                        };
                    }
                },0);
            }
        }
        System.out.println(checked.size()+" distinct references resolved against installed class descriptors");
    }
}
