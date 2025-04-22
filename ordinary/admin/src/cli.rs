use clap::{Parser, Subcommand};
use ordinary::{Admin, AdminClient, EnvConfig};

#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Init {
        /// path where the environment should be created
        environment: String,
        port: String,
        /// admin password
        password: String,
    },
    Start {
        /// environment path
        environment: String,
    },

    // auth ops
    Login {
        domain: String,

        username: String,
        password: String,
        mfa_code: String,
    },
    Logout {
        domain: String,
    },

    // group ops
    // create, assign (user|app)
    Group {
        domain: String,

        #[command(subcommand)]
        command: GroupSubcommands,
    },

    // user ops
    // create, delete, list
    User {
        domain: String,

        #[command(subcommand)]
        command: UserSubcommands,
    },

    // app ops
    Deploy {
        domain: String,

        app: String,
    },
    List {
        domain: String,
    },
    Bridge {
        domain: String,

        app: String,
        remote: String,
    },
    Kill {
        domain: String,

        app: String,
    },
    Erase {
        domain: String,

        app: String,
    },

    Add {
        domain: String,

        app: String,
        plugin: String,
    },
    Install {
        domain: String,

        app: String,
        extension: String,
    },
    Upload {
        domain: String,

        app: String,
        template: String,
    },
}

#[derive(Subcommand)]
enum GroupSubcommands {
    List,
    Create {
        name: String,
    },
    Assign {
        /// app or user
        entity: String,
        group: String,
    },
    Remove {
        /// app or user
        entity: String,
        group: String,
    },
}

#[derive(Subcommand)]
enum UserSubcommands {
    List,
    /// username can't collide with app names
    Create {
        username: String,
        password: String,
        /// has to start assigned to at least one group
        group: String,
    },
    Delete {
        username: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match &cli.command {
        // operations that are only run from command line
        Commands::Init {
            environment,
            port,
            password,
        } => {
            let qr_code = Admin::init(environment, port, password)?;
            println!("data:image/png;base64,{qr_code}")
        }
        Commands::Start { environment } => {
            let config_file = std::fs::read_to_string(format!(
                "./.ordinary/environments/{}/Config.toml",
                environment
            ))?;
            let config: EnvConfig = toml::from_str(&config_file)?;

            let admin = Admin::new(config)?;

            admin.start().await?;
        }

        // once admin server is running these hit it from the
        // remote. you should only need to ssh into the server
        // you want to run the server on, once. then everything
        // can be done from the remote machine.
        Commands::Login {
            domain,
            username,
            password,
            mfa_code,
        } => {
            AdminClient::login(domain, username, password, mfa_code).await?;
        }
        Commands::Logout { domain } => {}

        Commands::Group { domain, command } => match command {
            GroupSubcommands::List => {}
            GroupSubcommands::Create { name } => {}
            GroupSubcommands::Assign { group, entity } => {}
            GroupSubcommands::Remove { group, entity } => {}
        },

        Commands::User { domain, command } => match command {
            UserSubcommands::List => {}
            UserSubcommands::Create {
                username,
                password,
                group,
            } => {}
            UserSubcommands::Delete { username } => {}
        },

        Commands::Deploy { domain, app } => {
            println!("deploy app");
        }
        Commands::List { domain } => {}
        Commands::Bridge {
            domain,
            app,
            remote,
        } => {
            println!("bridge {app} to {remote}");
        }
        Commands::Kill { domain, app } => {
            println!("kill {app}");
        }
        Commands::Erase { domain, app } => {
            println!("erase {app}");
        }
        Commands::Add {
            domain,
            app,
            plugin,
        } => {}
        Commands::Install {
            domain,
            app,
            extension,
        } => {
            println!("install {extension} for {app}");
        }
        Commands::Upload {
            domain,
            app,
            template,
        } => {
            println!("upload {template} for {app}");
        }
    };

    Ok(())
}
