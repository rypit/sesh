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
    /// A project volume's files as a tar stream into `path`, read through
    /// a throwaway container with no network and the volume read-only.
    fn volume_to_file(&self, volume: &str, image: &str, path: &Path) -> Result<()>;
    /// Fills a project volume, creating it, from a tar file.
    fn volume_from_file(&self, volume: &str, image: &str, path: &Path) -> Result<()>;
    /// What an image prints when run with `args`, with no network (the
    /// gateway image's `--version`, specs/017).
    fn image_output(&self, image: &str, args: &[&str]) -> Result<String>;
}

/// How long an image's one-shot answer (`--version`, `schema`,
/// `features`) may take, a first pull included.
const IMAGE_ANSWER: std::time::Duration = std::time::Duration::from_secs(120);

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
        let mut c = Command::new("docker");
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
        Command::new("docker")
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
        let mut c = Command::new("docker");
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
        match Command::new("docker")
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
        let mut child = Command::new("docker")
            .args(&a)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("can't run `docker`; is Docker installed and running?")?;
        let deadline = std::time::Instant::now() + IMAGE_ANSWER;
        loop {
            if child.try_wait()?.is_some() {
                break;
            }
            if std::time::Instant::now() > deadline {
                let _ = self.docker(&["rm", "-f", &name]);
                let _ = child.kill();
                let _ = child.wait();
                bail!(
                    "{image} didn't answer `{}`: is it older than this sesh? build it with `make images IMAGES=gateway`",
                    args.join(" ")
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let out = child.wait_with_output()?;
        if !out.status.success() {
            bail!("can't run {image}");
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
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
        let mut c = Command::new("docker");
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
