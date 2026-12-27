package irisflare;
import irisflare.Slide.V;
public class Check implements Slide.Surface {
    int count,light,ink;
    long result=0;
    public void quad(V a,V b,V c,V d,int color){
        for(V v:new V[]{a,b,c,d}){
            if(!Double.isFinite(v.len()) || v.len()>70) throw new AssertionError(v);
            result=result*31+v.hashCode();
        }
        result=result*31+color;
        if(color==0x030306)ink++;
        if(color==0xffffff)light++;
        count++;
    }
    public static void main(String[] args){
        Check c=new Check();
        V eye=new V(-3,2,5);
        if(args.length>0){
            for(int kind:new int[]{1,2})for(int f=1;f<120;f+=3)
                new Pulse(c,f/60.,9,1.58,1.02,false,eye,kind).play();
            System.out.println(c.result+" "+c.count);
            return;
        }
        int steps=0;
        for(boolean lite:new boolean[]{true,false}){
            int peak=0;
            for(double d:new double[]{1.3,4,9,22,40})for(double h:new double[]{.55,3.8}){
                for(int i=0;i<=252;i++){
                    c.count=c.ink=c.light=0;
                    Pulse p=new Pulse(c,i/60.,d,1.58,h,lite,eye,0);
                    p.play();
                    if((c.ink>0 && c.light>0)!=(i>=61 && i<65))throw new AssertionError("Impact "+i);
                    if((i==0||i>=247)&&c.count>0)throw new AssertionError("Outside "+i);
                    if((i>=2&&i<212)&&c.count==0)throw new AssertionError("Empty "+i);
                    peak=Math.max(peak,c.count);
                    steps++;
                }
            }
            System.out.println("lite="+lite+" peak="+peak);
        }
        System.out.println(steps+" samples passed");
    }
}
