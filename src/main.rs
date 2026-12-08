//! `bmo-drive`: the service, its command and its harness plugin in one binary (`docs/api.md`, 「The
//! command」).

use std::path::PathBuf;
use std::process::ExitCode;

use bmo_drive::client::DriveClient;
use bmo_drive::command::{self, Failure, NOUNS, ShareArgs};
use bmo_drive::settings::Settings;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
  name = "bmo-drive",
  version = bmo_drive::VERSION,
  about = "The file viewer, its share links and its harness plugin"
)]
struct Command {
  #[command(subcommand)]
  word: Word,
}

#[derive(Subcommand)]
enum Word {
  /// Opens the store and answers the routes.
  Serve,
  /// Whether the service the settings name answers ready; ends 0 where it does.
  Health,
  /// Serves the harness tools over MCP on standard input and output.
  Mcp {
    /// The service's base address; the settings' own where none is given.
    #[arg(long, value_name = "url")]
    address: Option<String>,
    /// The owner key the tools act for; the settings' `owners.command` where none is given.
    #[arg(long, value_name = "key", env = "BMO_DRIVE_OWNER")]
    owner: Option<String>,
  },
  /// Answers one call of the hosted tool on standard input and output.
  Tool,
  /// Prints the OpenAPI document the code generates.
  Openapi,
  /// Prints how a console reaches the service, as one JSON object, for a deployment's console probe.
  ConsoleReach,
  /// The nouns this command carries, one a line.
  Nouns,
  /// Brings the deployment's settings file to what this release reads, and asks the account service it names
  /// whether it answers; a deployment runs it before the flip.
  SettleSettings {
    /// The settings file; the settings folder's `settings.local.toml`, the deployment's link to its own file,
    /// where none is given.
    #[arg(long)]
    file: Option<PathBuf>,
  },
  /// Moves the old archive's share links from the item's export into this service's store (TODO #1923).
  Import {
    /// The export directory the item's export hand wrote.
    #[arg(long)]
    export: PathBuf,
    /// The store's SQLite file; made and migrated where it does not stand.
    #[arg(long)]
    database: PathBuf,
    /// Reads the export and reports what it would write, writing nothing.
    #[arg(long)]
    dry_run: bool,
  },
  /// The file viewer's entries.
  File {
    #[command(subcommand)]
    word: FileWord,
  },
  /// A share link for a file or folder, as `file share` makes it.
  #[command(name = "file-share")]
  FileShare(ShareArgs),
}

#[derive(Subcommand)]
enum FileWord {
  /// A share link for a file or folder of the file viewer, a path on this machine or one inside a place;
  /// the links standing with --list, and one taken away with --remove.
  Share(ShareArgs),
}

#[tokio::main]
async fn main() -> ExitCode {
  let command = Command::parse();

  // The hosted tool reads the deployment's settings from the data root its call's record names, so it is
  // answered before the settings the service and the command are started with are read.
  if let Word::Tool = command.word {
    let mut input = String::new();

    if let Err(why) = std::io::Read::read_to_string(&mut std::io::stdin(), &mut input) {
      eprintln!("bmo-drive: the call could not be read: {why}");
      return ExitCode::FAILURE;
    }
    println!("{}", bmo_drive::tool::answer(&input).await);

    return ExitCode::SUCCESS;
  }

  match command.word {
    Word::Nouns => {
      NOUNS.iter().for_each(|noun| println!("{noun}"));
      return ExitCode::SUCCESS;
    }
    Word::Openapi => {
      print!("{}", bmo_drive::openapi::openapi_json());
      return ExitCode::SUCCESS;
    }
    // The import reads its own arguments and never the deployment's settings.
    Word::Import {
      export,
      database,
      dry_run,
    } => {
      return match bmo_drive::import::run(&database, &export, dry_run).await {
        Ok(report) => {
          report.lines().iter().for_each(|line| println!("{line}"));
          if report.sample.failures.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Err(why) => {
          eprintln!("bmo-drive: {why}");
          ExitCode::FAILURE
        }
      };
    }
    // The settle reads the deployment's file before this release's settings can be read from it.
    Word::SettleSettings { file } => return settle_settings(file).await,
    _ => {}
  }

  let settings = match Settings::load() {
    Ok(settings) => settings,
    Err(why) => {
      eprintln!("bmo-drive: {why}");
      return ExitCode::FAILURE;
    }
  };
  let done = match command.word {
    Word::Serve => bmo_drive::serve(settings).await,
    Word::Health => bmo_drive::health::ask(&settings).await,
    Word::ConsoleReach => {
      println!("{}", bmo_drive::console::reach(&settings));
      Ok(())
    }
    Word::Mcp { address, owner } => {
      let client = match address {
        Some(address) => DriveClient::new(address, settings.server.token.clone())
          .with_owner(settings.owners.command.clone()),
        None => DriveClient::of_settings(&settings),
      };
      let client = match owner.filter(|owner| !owner.is_empty()) {
        Some(owner) => client.with_owner(owner),
        None => client,
      };

      bmo_drive::mcp::serve(client).await
    }
    Word::Nouns | Word::Openapi => Ok(()),
    Word::Tool => unreachable!("the hosted tool is answered before the settings are read"),
    Word::Import { .. } => unreachable!("the import is answered before the settings are read"),
    Word::SettleSettings { .. } => unreachable!("the settle is answered before the settings are read"),
    Word::File {
      word: FileWord::Share(asked),
    }
    | Word::FileShare(asked) => return shared(command::file_share(settings, asked).await),
  };

  match done {
    Ok(()) => ExitCode::SUCCESS,
    Err(why) => {
      eprintln!("bmo-drive: {why}");
      ExitCode::FAILURE
    }
  }
}

/// What `file share` printed, and how it ended.
fn shared(done: Result<Vec<String>, Failure>) -> ExitCode {
  match done {
    Ok(lines) => {
      lines.iter().for_each(|line| println!("{line}"));
      ExitCode::SUCCESS
    }
    Err(Failure::Partly(lines)) => {
      lines.iter().for_each(|line| println!("{line}"));
      ExitCode::FAILURE
    }
    Err(Failure::Refused(why)) => {
      eprintln!("{why}");
      ExitCode::FAILURE
    }
  }
}

/// The deployment's settings file settled and the account service asked through it (`docs/api.md`, 「Settings an
/// earlier install wrote」): bmo-web's files read beside the file the link names, what was added said by key name
/// alone, never a value.
async fn settle_settings(file: Option<PathBuf>) -> ExitCode {
  let file = match file {
    Some(file) => file,
    None => match bmo_drive::settings::folder() {
      Ok(folder) => folder.join(bmo_drive::settings::LOCAL_SETTINGS_FILE),
      Err(why) => {
        eprintln!("bmo-drive: settings: {why}");
        return ExitCode::FAILURE;
      }
    },
  };
  let settled = std::fs::canonicalize(&file)
    .map_err(|why| format!("{} could not be found: {why}", file.display()))
    .and_then(|target| {
      let beside = target.parent().map(PathBuf::from).unwrap_or_default();
      let settled = bmo_drive::settle::settle(
        &target,
        &beside.join(bmo_drive::settle::SERVICE_FILE),
        &beside.join(bmo_drive::settle::TOKEN_FILE),
      )?;

      Ok((target, settled))
    });
  let (target, settled) = match settled {
    Ok(settled) => settled,
    Err(why) => {
      eprintln!("bmo-drive: settings: {why}");
      return ExitCode::FAILURE;
    }
  };

  if settled.added.is_empty() {
    println!("settings: {} names the account service already", target.display());
  } else {
    println!("settings: {} gained accounts.{}", target.display(), settled.added.join(", accounts."));
  }
  match bmo_drive::settle::answering(&target).await {
    Ok(()) => {
      println!("settings: the account service it names answers its token");
      ExitCode::SUCCESS
    }
    Err(why) => {
      eprintln!("bmo-drive: settings: {why}");
      ExitCode::FAILURE
    }
  }
}
