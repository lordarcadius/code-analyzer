package sample;

public class Main {
    // FIXME: read the limit from the config file
    private static final int LIMIT = 5;

    public static void main(String[] args) {
        for (String arg : args) {
            if (arg.length() > LIMIT) {
                System.out.println(arg);
            }
        }
    }
}
