//! Seam: the only module that runs `docker compose`.

use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A published port of a service, as Docker reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub address: String,
    pub host_port: u16,
    pub target_port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceState {
    pub service: String,
    /// e.g. "running", "exited".
    pub state: String,
    /// e.g. "healthy", "starting", "unhealthy", or "" when there is no check.
    pub health: String,
    pub published: Vec<Published>,
    /// The image the container runs, as Compose reports it (e.g.
    /// `ntfy:v2.38.2`): the doctor's `minimum-versions` (specs/037).
    pub image: String,
}

/// One container's memory and CPU at one moment, as `docker stats`
/// reports them (the eval's measures, specs/108 FR-053, FR-054).
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerStats {
    /// The Compose service the container runs.
    pub service: String,
    /// Memory in use, in bytes.
    pub mem_bytes: u64,
    /// CPU in use, in percent of one core.
    pub cpu_percent: f64,
}

/// What `remove_network_if_unused` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkRemoval {
    Removed,
    Absent,
    /// Still in use by these containers; left alone.
    InUse(Vec<String>),
}

/// sesh's health checks set `start_interval` (a quick first check while
/// a service starts), which Docker Engine has had since 25.0. An older
/// one refuses the Compose file; its own message doesn't say what to do.
/// The hint names the version sesh needs as a whole (`setup::MINIMUM_ENGINE`,
/// 28, for networks with no address on the host's side, ADR 0052).
fn old_docker_hint(stderr: &str) -> &'static str {
    let s = stderr.to_lowercase();
    if s.contains("start_interval") || s.contains("start interval") || s.contains("startinterval") {
        "\nsesh needs Docker Engine 28 or later (a current Docker Desktop or OrbStack): update Docker, then run `sesh up` again"
    } else {
        ""
    }
}

/// What `docker` says of its engine (specs/048 FR-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Engine {
    /// There is no `docker` command.
    Missing,
    /// There is, and its engine doesn't answer.
    Stopped,
    /// The engine's version, as it gives it.
    Version(String),
}

pub trait Compose {
    /// Whether Docker is there and answers, and its engine's version.
    fn engine(&self) -> Engine;
    /// Starts services and waits until each is healthy.
    fn up(&self, services: &[&str]) -> Result<()>;
    /// Starts services without waiting for them to be healthy (only for
    /// what each depends on), so that they come up while `sesh up` goes
    /// on; a later `up` of the same services waits for them.
    fn start(&self, services: &[&str]) -> Result<()>;
    fn restart(&self, service: &str) -> Result<()>;
    fn down(&self, remove_volumes: bool) -> Result<()>;
    fn ps(&self) -> Result<Vec<ServiceState>>;
    /// Runs SQL in the postgres service as the database owner, on stdin
    /// (so nothing in it, such as a password, appears in a process list).
    /// Returns psql's unaligned output.
    fn exec_sql(&self, database: &str, sql: &str) -> Result<String>;
    /// The address ranges Docker assigned to one of the project's networks
    /// (`<project>_<network>`), in CIDR form (specs/008 research.md R10).
    fn network_subnets(&self, network: &str) -> Result<Vec<String>>;
    /// Removes a project network if nothing uses it.
    fn remove_network_if_unused(&self, network: &str) -> Result<NetworkRemoval>;
    /// Each running service's networks, by Compose network name (without
    /// the project prefix), for the doctor's layout check.
    fn service_networks(&self) -> Result<Vec<(String, Vec<String>)>>;
    /// The project's networks, without the project prefix (to remove a
    /// removed agent's networks: specs/009).
    fn project_networks(&self) -> Result<Vec<String>>;
    /// Runs a command in a running service's container and returns its
    /// standard output (the doctor's runtime check: specs/009).
    fn exec(&self, service: &str, args: &[&str]) -> Result<String>;
    /// Whether the project's volume (`<project>_<volume>`) exists: the up
    /// guard's "the stack has data" (specs/014 data-model.md).
    fn volume_exists(&self, volume: &str) -> Result<bool>;
    /// Stops services, leaving their containers and volumes.
    fn stop(&self, services: &[&str]) -> Result<()>;
    /// Removes a stopped service's containers and the project volume.
    fn remove_volume(&self, service: &str, volume: &str) -> Result<()>;
    /// Runs a command in a service and streams its stdout, binary-safe,
    /// into `path` (specs/017: database dumps).
    fn exec_to_file(&self, service: &str, args: &[&str], path: &Path) -> Result<()>;
    /// Runs a command in a service with `path` streamed to its stdin.
    fn exec_from_file(&self, service: &str, args: &[&str], path: &Path) -> Result<()>;
    /// Freezes services' processes, so their files hold still; `unpause`
    /// resumes them.
    fn pause(&self, services: &[&str]) -> Result<()>;
    fn unpause(&self, services: &[&str]) -> Result<()>;
    /// The project's volumes, without the project prefix.
    fn project_volumes(&self) -> Result<Vec<String>>;
    /// Deletes a project volume no service mounts; one not there is no
    /// error (a removed person's folder, specs/108).
    fn drop_volume(&self, volume: &str) -> Result<()>;
    /// A project volume's files as a tar stream into `path`, read through
    /// a throwaway container with no network and the volume read-only.
    fn volume_to_file(&self, volume: &str, image: &str, path: &Path) -> Result<()>;
    /// Fills a project volume, creating it, from a tar file.
    fn volume_from_file(&self, volume: &str, image: &str, path: &Path) -> Result<()>;
    /// Makes a project volume, labelled as Compose labels its own, whose
    /// top folder belongs to `owner` (`uid:gid`) alone: a person's folder,
    /// which the gateway writes as 65534 (specs/108).
    fn make_owned_volume(&self, volume: &str, image: &str, owner: &str) -> Result<()>;
    /// What an image prints when run with `args`, with no network (the
    /// gateway image's `--version`, specs/017).
    fn image_output(&self, image: &str, args: &[&str]) -> Result<String>;
    /// The gateway image this command runs and asks: its id, resolved
    /// once per command (specs/073 US6), so the schema it runs as the
    /// database owner is the image's that then serves.
    fn gateway_image(&self) -> String {
        crate::gateway_image::DEFAULT.to_string()
    }
    /// Each service's image as the Compose files name it, by service
    /// (the doctor's `images`, specs/073 US3).
    fn configured_images(&self) -> Result<Vec<(String, String)>>;
    /// When an image was built (Docker's `Created`, RFC 3339), or `None`
    /// when Docker has no such image (the doctor's `image-age`).
    fn image_created(&self, image: &str) -> Result<Option<String>>;
    /// Each running container of the project's memory and CPU now, from
    /// Docker's own counters: nothing is read inside a container (specs/108
    /// FR-054). None where Docker isn't asked.
    fn stats(&self) -> Result<Vec<ContainerStats>> {
        Ok(vec![])
    }
}

/// A size as `docker stats` prints one (`12.5MiB`, `1.2GiB`, `512kB`,
/// `0B`), in bytes.
pub fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim();
    let split = s.find(|c: char| c.is_ascii_alphabetic())?;
    let (n, unit) = s.split_at(split);
    let n: f64 = n.trim().parse().ok()?;
    let mul = match unit {
        "B" => 1.0,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        "TiB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((n * mul).round() as u64)
}

/// `docker stats --no-stream --format '{{json .}}'` lines, with each
/// container's id mapped to its service by `services`.
pub fn parse_stats(out: &str, services: &[(String, String)]) -> Vec<ContainerStats> {
    out.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| {
            let id = v["ID"].as_str()?;
            let service = services
                .iter()
                .find(|(i, _)| i.starts_with(id) || id.starts_with(i.as_str()))
                .map(|(_, s)| s.clone())?;
            let used = v["MemUsage"].as_str()?.split('/').next()?;
            let cpu = v["CPUPerc"].as_str()?.trim().trim_end_matches('%');
            Some(ContainerStats {
                service,
                mem_bytes: parse_size(used)?,
                cpu_percent: cpu.parse().ok()?,
            })
        })
        .collect()
}

/// What `docker` and `docker compose` get of the operator's environment
/// (specs/073 US3): where the programs are, the home their settings are
/// in, and Docker's own client settings. Nothing else of the shell
/// reaches Compose's interpolation: the stack's values are the ones sesh
/// passes, by name.
pub const HOST_ENV: &[&str] = &[
    "PATH",
    "HOME",
    "TMPDIR",
    "DOCKER_HOST",
    "DOCKER_CONTEXT",
    "DOCKER_CONFIG",
    "DOCKER_CERT_PATH",
    "DOCKER_TLS_VERIFY",
    // An `ssh://` DOCKER_HOST signs in with the operator's agent.
    "SSH_AUTH_SOCK",
];

/// `docker`, with a cleared environment but [`HOST_ENV`], read by `get`.
fn docker_with(get: impl Fn(&str) -> Option<String>) -> Command {
    let mut c = Command::new("docker");
    c.env_clear();
    for k in HOST_ENV {
        if let Some(v) = get(k) {
            c.env(k, v);
        }
    }
    c
}

/// `docker`, with the operator's environment cleared but [`HOST_ENV`].
fn docker() -> Command {
    docker_with(|k| std::env::var(k).ok())
}

/// How long an image's one-shot answer (`--version`, `schema`,
/// `features`) may take, a first pull included.
const IMAGE_ANSWER: std::time::Duration = std::time::Duration::from_secs(120);

/// Waits for `child` to end, at most `within`: how it ended and all it
/// printed, or `None` if it was still running then (the caller stops
/// it). What it prints is read as it comes. Left in the pipe until the
/// child ended, an answer larger than the pipe holds (64 KiB, or a page
/// on a busy host) would block the child's write, and it would never end.
fn answered(
    child: &mut std::process::Child,
    within: std::time::Duration,
) -> Result<Option<(std::process::ExitStatus, Vec<u8>)>> {
    use std::io::Read;
    let reader = child.stdout.take().map(|mut out| {
        std::thread::spawn(move || {
            let mut all = Vec::new();
            let _ = out.read_to_end(&mut all);
            all
        })
    });
    let deadline = std::time::Instant::now() + within;
    loop {
        if let Some(status) = child.try_wait()? {
            let out = match reader {
                Some(r) => r.join().unwrap_or_default(),
                None => Vec::new(),
            };
            return Ok(Some((status, out)));
        }
        if std::time::Instant::now() > deadline {
            // The reader ends by itself once the caller stops the child.
            return Ok(None);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Runs `docker compose -p <project> --env-file <secrets> -f <files…>`.
pub struct DockerCompose {
    pub project: String,
    pub files: Vec<PathBuf>,
    pub env_file: PathBuf,
    /// Extra variables for interpolation (data dir, ports).
    pub vars: Vec<(String, String)>,
}

impl DockerCompose {
    fn command(&self) -> Command {
        self.command_with(docker())
    }

    fn command_with(&self, mut c: Command) -> Command {
        c.arg("compose").arg("-p").arg(&self.project);
        c.arg("--env-file").arg(&self.env_file);
        for f in &self.files {
            c.arg("-f").arg(f);
        }
        for (k, v) in &self.vars {
            c.env(k, v);
        }
        c
    }

    fn docker(&self, args: &[&str]) -> Result<std::process::Output> {
        docker()
            .args(args)
            .output()
            .context("can't run `docker`; is Docker installed and running?")
    }

    /// Runs `cmd` with its stdout into `out` and/or its stdin from `inp`.
    fn stream(cmd: &mut Command, what: &str, out: Option<&Path>, inp: Option<&Path>) -> Result<()> {
        if let Some(p) = out {
            cmd.stdout(
                std::fs::File::create(p).with_context(|| format!("can't write {}", p.display()))?,
            );
        }
        if let Some(p) = inp {
            cmd.stdin(
                std::fs::File::open(p).with_context(|| format!("can't read {}", p.display()))?,
            );
        }
        let o = cmd
            .stderr(std::process::Stdio::piped())
            .output()
            .with_context(|| format!("can't run {what}; is Docker installed and running?"))?;
        if !o.status.success() {
            // Only the first line: never an echo of the data.
            let err = String::from_utf8_lossy(&o.stderr);
            bail!("{what} failed: {}", err.lines().next().unwrap_or("").trim());
        }
        Ok(())
    }

    /// An image's id (`sha256:…`), or `None` when Docker has no such
    /// image or doesn't answer.
    pub fn image_id(&self, image: &str) -> Option<String> {
        let out = self
            .docker(&["image", "inspect", "--format", "{{.Id}}", image])
            .ok()?;
        let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && id.starts_with("sha256:")).then_some(id)
    }

    fn run(&self, args: &[&str]) -> Result<String> {
        let out = self
            .command()
            .args(args)
            .output()
            .context("can't run `docker compose`; is Docker installed and running?")?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            bail!(
                "`docker compose {}` failed: {}{}",
                args.join(" "),
                err.trim(),
                old_docker_hint(&err)
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

impl Compose for DockerCompose {
    fn gateway_image(&self) -> String {
        self.vars
            .iter()
            .find(|(k, _)| k == "SESH_GATEWAY_IMAGE")
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| crate::gateway_image::DEFAULT.to_string())
    }

    fn configured_images(&self) -> Result<Vec<(String, String)>> {
        let out = self.run(&["config", "--format", "json"])?;
        Ok(parse_configured_images(&out))
    }

    fn stats(&self) -> Result<Vec<ContainerStats>> {
        let label = format!("label=com.docker.compose.project={}", self.project);
        let ps = self.docker(&[
            "ps",
            "--filter",
            &label,
            "--format",
            "{{.ID}} {{.Label \"com.docker.compose.service\"}}",
        ])?;
        if !ps.status.success() {
            bail!("`docker ps` failed");
        }
        let services: Vec<(String, String)> = String::from_utf8_lossy(&ps.stdout)
            .lines()
            .filter_map(|l| {
                let (id, service) = l.trim().split_once(' ')?;
                Some((id.to_string(), service.to_string()))
            })
            .collect();
        if services.is_empty() {
            return Ok(vec![]);
        }
        let mut args = vec!["stats", "--no-stream", "--format", "{{json .}}"];
        args.extend(services.iter().map(|(id, _)| id.as_str()));
        let out = self.docker(&args)?;
        if !out.status.success() {
            bail!("`docker stats` failed");
        }
        Ok(parse_stats(
            &String::from_utf8_lossy(&out.stdout),
            &services,
        ))
    }

    fn image_created(&self, image: &str) -> Result<Option<String>> {
        let out = self.docker(&["image", "inspect", "--format", "{{.Created}}", image])?;
        let created = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok((out.status.success() && !created.is_empty()).then_some(created))
    }

    fn exec_to_file(&self, service: &str, args: &[&str], path: &Path) -> Result<()> {
        let mut c = self.command();
        c.args(["exec", "-T", service]).args(args);
        Self::stream(
            &mut c,
            &format!("`{}` in {service}", args.join(" ")),
            Some(path),
            None,
        )
    }

    fn exec_from_file(&self, service: &str, args: &[&str], path: &Path) -> Result<()> {
        let mut c = self.command();
        c.args(["exec", "-T", service]).args(args);
        Self::stream(
            &mut c,
            &format!("`{}` in {service}", args.join(" ")),
            None,
            Some(path),
        )
    }

    fn pause(&self, services: &[&str]) -> Result<()> {
        let mut args = vec!["pause"];
        args.extend_from_slice(services);
        self.run(&args).map(|_| ())
    }

    fn unpause(&self, services: &[&str]) -> Result<()> {
        let mut args = vec!["unpause"];
        args.extend_from_slice(services);
        self.run(&args).map(|_| ())
    }

    fn drop_volume(&self, volume: &str) -> Result<()> {
        let name = format!("{}_{volume}", self.project);
        let out = self.docker(&["volume", "rm", &name])?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            if !err.contains("no such volume") && !err.contains("No such volume") {
                bail!("can't delete {name}: {}", err.trim());
            }
        }
        Ok(())
    }

    fn project_volumes(&self) -> Result<Vec<String>> {
        let filter = format!("label=com.docker.compose.project={}", self.project);
        let out = self.docker(&["volume", "ls", "-q", "--filter", &filter])?;
        if !out.status.success() {
            bail!("can't list Docker volumes");
        }
        let prefix = format!("{}_", self.project);
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|n| n.strip_prefix(&prefix).unwrap_or(n).to_string())
            .filter(|n| !n.is_empty())
            .collect())
    }

    fn volume_to_file(&self, volume: &str, image: &str, path: &Path) -> Result<()> {
        let mount = format!("{}_{volume}:/v:ro", self.project);
        let mut c = docker();
        c.args([
            "run",
            "--rm",
            "--network",
            "none",
            "-v",
            &mount,
            "--entrypoint",
            "tar",
            image,
        ])
        .args(["-C", "/v", "--numeric-owner", "-cpf", "-", "."]);
        Self::stream(
            &mut c,
            &format!("copying volume {volume}"),
            Some(path),
            None,
        )
    }

    fn engine(&self) -> Engine {
        match docker()
            .args(["version", "--format", "{{.Server.Version}}"])
            .output()
        {
            Err(_) => Engine::Missing,
            Ok(out) if !out.status.success() => Engine::Stopped,
            Ok(out) => Engine::Version(String::from_utf8_lossy(&out.stdout).trim().to_string()),
        }
    }

    fn image_output(&self, image: &str, args: &[&str]) -> Result<String> {
        // Named, so an image that doesn't answer (one older than this
        // sesh, which serves instead) is stopped, not left running.
        let name = format!(
            "sesh-ask-{}-{}",
            std::process::id(),
            crate::secrets::now_secs()
        );
        let mut a = vec!["run", "--rm", "--name", &name, "--network", "none", image];
        a.extend_from_slice(args);
        let mut child = docker()
            .args(&a)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("can't run `docker`; is Docker installed and running?")?;
        let Some((status, out)) = answered(&mut child, IMAGE_ANSWER)? else {
            let _ = self.docker(&["rm", "-f", &name]);
            let _ = child.kill();
            let _ = child.wait();
            bail!(
                "{image} didn't answer `{}`: is it older than this sesh? build it with `make images IMAGES=gateway`",
                args.join(" ")
            );
        };
        if !status.success() {
            bail!("can't run {image}");
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    fn volume_from_file(&self, volume: &str, image: &str, path: &Path) -> Result<()> {
        let name = format!("{}_{volume}", self.project);
        // Labelled as Compose labels its own, so `up` adopts it.
        let created = self.docker(&[
            "volume",
            "create",
            "--label",
            &format!("com.docker.compose.project={}", self.project),
            "--label",
            &format!("com.docker.compose.volume={volume}"),
            &name,
        ])?;
        if !created.status.success() {
            bail!("can't create volume {volume}");
        }
        let mount = format!("{name}:/v");
        let mut c = docker();
        c.args([
            "run",
            "--rm",
            "-i",
            "--network",
            "none",
            "-v",
            &mount,
            "--entrypoint",
            "tar",
            image,
        ])
        .args(["-C", "/v", "--numeric-owner", "-xpf", "-"]);
        Self::stream(
            &mut c,
            &format!("restoring volume {volume}"),
            None,
            Some(path),
        )
    }

    fn make_owned_volume(&self, volume: &str, image: &str, owner: &str) -> Result<()> {
        if !owner.bytes().all(|b| b.is_ascii_digit() || b == b':') {
            bail!("an owner is a uid:gid");
        }
        let name = format!("{}_{volume}", self.project);
        let created = self.docker(&[
            "volume",
            "create",
            "--label",
            &format!("com.docker.compose.project={}", self.project),
            "--label",
            &format!("com.docker.compose.volume={volume}"),
            &name,
        ])?;
        if !created.status.success() {
            bail!("can't create volume {volume}");
        }
        let mount = format!("{name}:/v");
        let script = format!("chown {owner} /v && chmod 0700 /v");
        let out = self.docker(&[
            "run",
            "--rm",
            "--network",
            "none",
            "-v",
            &mount,
            "--entrypoint",
            "sh",
            image,
            "-c",
            &script,
        ])?;
        if !out.status.success() {
            bail!(
                "can't give {volume} to the gateway: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(())
    }

    fn volume_exists(&self, volume: &str) -> Result<bool> {
        let name = format!("{}_{volume}", self.project);
        Ok(self
            .docker(&["volume", "inspect", "--format", "{{.Name}}", &name])?
            .status
            .success())
    }

    fn stop(&self, services: &[&str]) -> Result<()> {
        let mut args = vec!["stop"];
        args.extend_from_slice(services);
        self.run(&args).map(|_| ())
    }

    fn remove_volume(&self, service: &str, volume: &str) -> Result<()> {
        self.run(&["rm", "-f", "-s", service])?;
        let name = format!("{}_{volume}", self.project);
        let out = self.docker(&["volume", "rm", &name])?;
        if !out.status.success() {
            bail!(
                "can't remove {name}: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(())
    }

    fn up(&self, services: &[&str]) -> Result<()> {
        let mut args = vec!["up", "-d", "--wait", "--remove-orphans"];
        args.extend_from_slice(services);
        self.run(&args).map(|_| ())
    }

    fn start(&self, services: &[&str]) -> Result<()> {
        let mut args = vec!["up", "-d", "--remove-orphans"];
        args.extend_from_slice(services);
        self.run(&args).map(|_| ())
    }

    fn restart(&self, service: &str) -> Result<()> {
        self.run(&["up", "-d", "--wait", "--force-recreate", service])
            .map(|_| ())
    }

    fn down(&self, remove_volumes: bool) -> Result<()> {
        // The profile, so a stopped on-demand service goes too (specs/067).
        let p = sesh_core::layout::ON_DEMAND_PROFILE;
        if remove_volumes {
            self.run(&["--profile", p, "down", "-v"]).map(|_| ())
        } else {
            self.run(&["--profile", p, "down"]).map(|_| ())
        }
    }

    fn ps(&self) -> Result<Vec<ServiceState>> {
        parse_ps(&self.run(&["ps", "--all", "--format", "json"])?)
    }

    fn exec_sql(&self, database: &str, sql: &str) -> Result<String> {
        use std::io::Write;
        let mut child = self
            .command()
            .args([
                "exec",
                "-T",
                "postgres",
                "psql",
                "-U",
                "sesh",
                "-d",
                database,
                "-At",
                "-v",
                "ON_ERROR_STOP=1",
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .context("can't run `docker compose exec`")?;
        child
            .stdin
            .take()
            .context("no stdin")?
            .write_all(sql.as_bytes())?;
        let out = child.wait_with_output()?;
        if !out.status.success() {
            // stderr may echo SQL; report only its first line, never the input.
            let err = String::from_utf8_lossy(&out.stderr);
            bail!("psql failed: {}", err.lines().next().unwrap_or("").trim());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn network_subnets(&self, network: &str) -> Result<Vec<String>> {
        let name = format!("{}_{network}", self.project);
        let out = self.docker(&[
            "network",
            "inspect",
            "-f",
            "{{range .IPAM.Config}}{{.Subnet}} {{end}}",
            &name,
        ])?;
        if !out.status.success() {
            bail!("can't inspect {name}");
        }
        Ok(String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .map(str::to_string)
            .collect())
    }

    fn remove_network_if_unused(&self, network: &str) -> Result<NetworkRemoval> {
        let name = format!("{}_{network}", self.project);
        let out = self.docker(&[
            "network",
            "inspect",
            "-f",
            "{{range .Containers}}{{.Name}} {{end}}",
            &name,
        ])?;
        if !out.status.success() {
            return Ok(NetworkRemoval::Absent);
        }
        let users: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if !users.is_empty() {
            return Ok(NetworkRemoval::InUse(users));
        }
        let rm = self.docker(&["network", "rm", &name])?;
        if !rm.status.success() {
            bail!(
                "can't remove {name}: {}",
                String::from_utf8_lossy(&rm.stderr).trim()
            );
        }
        Ok(NetworkRemoval::Removed)
    }

    fn service_networks(&self) -> Result<Vec<(String, Vec<String>)>> {
        let prefix = format!("{}_", self.project);
        let ids = self.run(&["ps", "-q"])?;
        let mut out = vec![];
        for id in ids.split_whitespace() {
            let o = self.docker(&[
                "inspect",
                "-f",
                "{{index .Config.Labels \"com.docker.compose.service\"}}|{{range $k, $v := .NetworkSettings.Networks}}{{$k}} {{end}}",
                id,
            ])?;
            if !o.status.success() {
                continue;
            }
            let text = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let Some((service, nets)) = text.split_once('|') else {
                continue;
            };
            let nets = nets
                .split_whitespace()
                .map(|n| n.strip_prefix(&prefix).unwrap_or(n).to_string())
                .collect();
            out.push((service.to_string(), nets));
        }
        out.sort();
        Ok(out)
    }

    fn project_networks(&self) -> Result<Vec<String>> {
        let prefix = format!("{}_", self.project);
        let label = format!("label=com.docker.compose.project={}", self.project);
        let out = self.docker(&["network", "ls", "--filter", &label, "--format", "{{.Name}}"])?;
        if !out.status.success() {
            bail!("can't list the project's networks");
        }
        Ok(String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .map(|n| n.strip_prefix(&prefix).unwrap_or(n).to_string())
            .collect())
    }

    fn exec(&self, service: &str, args: &[&str]) -> Result<String> {
        let mut a = vec!["exec", "-T", service];
        a.extend_from_slice(args);
        self.run(&a)
    }
}

/// Parses `docker compose ps --format json`, which is either one JSON array
/// or one JSON object per line depending on the Compose version.
pub fn parse_ps(text: &str) -> Result<Vec<ServiceState>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let items: Vec<Value> = if text.starts_with('[') {
        serde_json::from_str(text)?
    } else {
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(serde_json::from_str)
            .collect::<Result<_, _>>()?
    };
    Ok(items.iter().map(service_state).collect())
}

fn service_state(v: &Value) -> ServiceState {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let published = v
        .get("Publishers")
        .and_then(Value::as_array)
        .map(|ps| {
            ps.iter()
                .filter_map(|p| {
                    let host_port = p.get("PublishedPort")?.as_u64()? as u16;
                    if host_port == 0 {
                        return None; // exposed but not published
                    }
                    Some(Published {
                        address: p.get("URL")?.as_str()?.to_string(),
                        host_port,
                        target_port: p.get("TargetPort")?.as_u64()? as u16,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    ServiceState {
        service: s("Service"),
        state: s("State"),
        health: s("Health"),
        published,
        image: s("Image"),
    }
}

/// Each service's image from `docker compose config --format json`.
fn parse_configured_images(json: &str) -> Vec<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let mut out: Vec<(String, String)> = v["services"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, s)| Some((k.clone(), s["image"].as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_larger_than_a_pipe_holds_is_read_whole_and_a_silent_child_is_given_up_on() {
        // `sesh up` asks the gateway's image for its schema, which grows
        // with every feature's tables: past what a pipe holds, a child
        // nobody reads from never ends.
        let piped = |script: &str| {
            Command::new("sh")
                .args(["-c", script])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap()
        };
        let mut big = piped("head -c 300000 /dev/zero");
        let (status, out) = answered(&mut big, std::time::Duration::from_secs(20))
            .unwrap()
            .expect("it ends");
        assert!(status.success());
        assert_eq!(out.len(), 300_000);
        // One that never answers is the caller's to stop.
        let mut silent = piped("sleep 30");
        let waited = answered(&mut silent, std::time::Duration::from_millis(300)).unwrap();
        assert!(waited.is_none());
        let _ = silent.kill();
        let _ = silent.wait();
    }

    #[test]
    fn compose_gets_only_dockers_settings_and_what_sesh_passes() {
        // specs/073 US3 (F22): a variable in the operator's shell, such as
        // a test switch, an image or a secret's name, never reaches the
        // stack; the stack's values are those sesh passes by name.
        let shell = |k: &str| match k {
            "PATH" => Some("/usr/bin".to_string()),
            "HOME" => Some("/home/op".to_string()),
            "DOCKER_HOST" => Some("unix:///run/docker.sock".to_string()),
            "SESH_GATEWAY_TEST_FEATURES" | "SESH_BROWSER_IMAGE" | "LITELLM_MASTER_KEY" => {
                Some("planted".to_string())
            }
            _ => None,
        };
        let dc = DockerCompose {
            project: "sesh".into(),
            files: vec![],
            env_file: "/d/secrets.env".into(),
            vars: vec![("SESH_DATA_DIR".into(), "/d".into())],
        };
        let c = dc.command_with(docker_with(shell));
        let mut envs: Vec<(String, String)> = c
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                )
            })
            .collect();
        envs.sort();
        assert_eq!(
            envs,
            [
                ("DOCKER_HOST", "unix:///run/docker.sock"),
                ("HOME", "/home/op"),
                ("PATH", "/usr/bin"),
                ("SESH_DATA_DIR", "/d"),
            ]
            .map(|(k, v)| (k.to_string(), v.to_string()))
        );
        // And the rest of the shell is cleared, not inherited.
        assert!(format!("{c:?}").contains("env -i"), "{c:?}");
    }

    #[test]
    fn configured_images_are_read_by_service() {
        let json = r#"{"name": "sesh", "services": {"litellm": {"image": "ghcr.io/berriai/litellm:1@sha256:00"}, "gateway": {"image": "sha256:ab"}, "built": {"build": "."}}}"#;
        assert_eq!(
            parse_configured_images(json),
            [
                ("gateway", "sha256:ab"),
                ("litellm", "ghcr.io/berriai/litellm:1@sha256:00")
            ]
            .map(|(k, v)| (k.to_string(), v.to_string()))
        );
        assert!(parse_configured_images("not json").is_empty());
    }

    #[test]
    fn an_old_docker_is_told_what_to_update() {
        for refusal in [
            "services.gateway.healthcheck Additional property start_interval is not allowed",
            "Error response from daemon: start interval requires API version 1.44",
        ] {
            assert!(
                old_docker_hint(refusal).contains("Docker Engine 28"),
                "{refusal}"
            );
        }
        assert_eq!(old_docker_hint("no such service: gatewy"), "");
    }

    #[test]
    fn parses_lines_and_arrays() {
        let line = r#"{"Service":"open-webui","Image":"ghcr.io/open-webui/open-webui:v0.13.5","State":"running","Health":"healthy","Publishers":[{"URL":"127.0.0.1","TargetPort":8080,"PublishedPort":3000,"Protocol":"tcp"}]}
{"Service":"postgres","State":"running","Health":"healthy","Publishers":[{"URL":"","TargetPort":5432,"PublishedPort":0,"Protocol":"tcp"}]}"#;
        let a = parse_ps(line).unwrap();
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].published[0].address, "127.0.0.1");
        assert_eq!(a[0].published[0].host_port, 3000);
        assert_eq!(a[0].image, "ghcr.io/open-webui/open-webui:v0.13.5");
        assert!(a[1].published.is_empty());
        let arr = format!("[{}]", line.replace('\n', ","));
        assert_eq!(parse_ps(&arr).unwrap(), a);
        assert!(parse_ps("").unwrap().is_empty());
    }

    #[test]
    fn docker_stats_sizes_and_lines_are_read() {
        assert_eq!(parse_size("0B"), Some(0));
        assert_eq!(parse_size("512kB"), Some(512_000));
        assert_eq!(parse_size("12.5MiB"), Some(13_107_200));
        assert_eq!(parse_size("1.5GiB"), Some(1_610_612_736));
        assert_eq!(parse_size("lots"), None);
        let out = concat!(
            r#"{"ID":"a1b2c3","MemUsage":"100MiB / 2GiB","CPUPerc":"12.50%"}"#,
            "\n",
            r#"{"ID":"ffff","MemUsage":"1GiB / 2GiB","CPUPerc":"1%"}"#,
            "\n",
            "not json\n",
        );
        let services = vec![("a1b2c3d4e5".to_string(), "gateway".to_string())];
        assert_eq!(
            parse_stats(out, &services),
            vec![ContainerStats {
                service: "gateway".into(),
                mem_bytes: 104_857_600,
                cpu_percent: 12.5,
            }],
            "only the project's containers, by service"
        );
    }
}
