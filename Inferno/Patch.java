import org.objectweb.asm.*;
import java.nio.file.*;
import java.util.Arrays;
import static org.objectweb.asm.Opcodes.*;

/** SAN 1.0.6 only. Keep the source on its own shot, never a global current caster. */
public class Patch {
    static final String SHOT="irisflare/Iris$Shot", PULSE="irisflare/Pulse", BRUSH="irisflare/Iris$Brush";
    static final String ENTITY="Lcom/cobblemon/mod/common/entity/pokemon/PokemonEntity;";
    static final String NOZZLE="Lirisflare/Nozzle;";
    static void patch(String cls) throws Exception {
        String path=cls+".class";
        ClassReader cr=new ClassReader(Files.readAllBytes(Path.of("inspect",path)));
        ClassWriter cw=new ClassWriter(cr,ClassWriter.COMPUTE_MAXS);
        int[] changes={0};
        cr.accept(new ClassVisitor(ASM9,cw){
            public void visit(int v,int a,String name,String sig,String parent,String[] interfaces){
                if(cls.equals(BRUSH)){
                    interfaces=Arrays.copyOf(interfaces,interfaces.length+1);
                    interfaces[interfaces.length-1]="irisflare/Emitter";
                }
                super.visit(v,a,name,sig,parent,interfaces);
                if(cls.equals(SHOT))cw.visitField(0,"infernoPose",NOZZLE,null,null).visitEnd();
                if(cls.equals(PULSE))cw.visitField(0,"infernoTime","D",null,null).visitEnd();
            }
            public MethodVisitor visitMethod(int access,String name,String desc,String sig,String[] ex){
                MethodVisitor mv=super.visitMethod(access,name,desc,sig,ex);
                if(cls.equals(SHOT)&&name.equals("point")&&desc.equals("("+ENTITY+ENTITY+")V")){
                    return new MethodVisitor(ASM9,mv){
                        public void visitInsn(int op){
                            if(op==RETURN){
                                mv.visitVarInsn(ALOAD,0);
                                mv.visitVarInsn(ALOAD,0);
                                mv.visitFieldInsn(GETFIELD,SHOT,"kind","I");
                                mv.visitVarInsn(ALOAD,1);
                                for(String field:new String[]{"x","y","z","dx","dz","size"}){
                                    mv.visitVarInsn(ALOAD,0);
                                    mv.visitFieldInsn(GETFIELD,SHOT,field,"D");
                                }
                                mv.visitMethodInsn(INVOKESTATIC,"irisflare/LivePose","bind","(I"+ENTITY+"DDDDDD)"+NOZZLE,false);
                                mv.visitFieldInsn(PUTFIELD,SHOT,"infernoPose",NOZZLE);
                                changes[0]++;
                            }
                            super.visitInsn(op);
                        }
                    };
                }
                if(!cls.equals(PULSE))return mv;
                if(name.equals("<init>"))return new MethodVisitor(ASM9,mv){
                    public void visitMethodInsn(int op,String owner,String method,String d,boolean itf){
                        super.visitMethodInsn(op,owner,method,d,itf);
                        if(owner.equals("java/lang/Object")&&method.equals("<init>")){
                            mv.visitVarInsn(ALOAD,0);
                            mv.visitVarInsn(DLOAD,2);
                            mv.visitFieldInsn(PUTFIELD,PULSE,"infernoTime","D");
                            changes[0]++;
                        }
                    }
                };
                if(!name.equals("play") || !desc.equals("()V")) return mv;
                return new MethodVisitor(ASM9,mv){
                    public void visitCode(){
                        super.visitCode();
                        Label original=new Label();
                        mv.visitVarInsn(ALOAD,0);
                        mv.visitFieldInsn(GETFIELD,PULSE,"kind","I");
                        mv.visitJumpInsn(IFNE,original);
                        mv.visitVarInsn(ALOAD,0);
                        mv.visitMethodInsn(INVOKESTATIC,"irisflare/Inferno","render","(Lirisflare/Pulse;)V",false);
                        mv.visitInsn(RETURN);
                        mv.visitLabel(original);
                        mv.visitFrame(F_SAME,0,null,0,null);
                        changes[0]++;
                    }
                };
            }
            public void visitEnd(){
                if(cls.equals(BRUSH)){
                    MethodVisitor m=cw.visitMethod(ACC_PUBLIC,"nozzle","()"+NOZZLE,null,null);
                    m.visitCode();
                    m.visitVarInsn(ALOAD,0);
                    m.visitFieldInsn(GETFIELD,BRUSH,"shot","L"+SHOT+";");
                    m.visitFieldInsn(GETFIELD,SHOT,"infernoPose",NOZZLE);
                    m.visitInsn(ARETURN);m.visitMaxs(0,0);m.visitEnd();
                    changes[0]++;
                }
                super.visitEnd();
            }
        },0);
        if(changes[0]!=(cls.equals(PULSE)?2:1))throw new IllegalStateException(cls);
        Files.createDirectories(Path.of("out/irisflare"));
        Files.write(Path.of("out",path),cw.toByteArray());
    }
    public static void main(String[] args)throws Exception{for(String cls:new String[]{SHOT,BRUSH,PULSE})patch(cls);}
}
