#[macro_export]
macro_rules! get_field_as_str {
    ($s:expr, $doc:expr, $var1:ident, $var2:ident) => {
        if let Some($var2) = $doc[stringify!($var1)][stringify!($var2)].as_str() {
            $s.$var1.$var2 = $var2.into();
        }
    };
}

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

#[macro_export]
macro_rules! smol_cmd {
    ($program: expr) => {
            smol::process::Command::new($program)
    };

    ($program: expr, $($arg: expr),*) => {
        {
            let mut cmd =  smol::process::Command::new($program);

            $(
                cmd.arg($arg);

            )*

            cmd
        }
    };
}
