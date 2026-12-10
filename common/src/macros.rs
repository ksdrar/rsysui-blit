#[macro_export]
macro_rules! cmd {
    ($program: expr) => {
        std::process::Command::new($program)
    };

    ($program: expr, $($arg: expr),*) => {
        {
            let mut cmd =  std::process::Command::new($program);

            $(
                cmd.arg($arg);

            )*


            cmd
        }
    };
}
