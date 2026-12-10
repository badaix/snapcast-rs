//! Snapcast client implementation

use std::error::Error;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, bail};
use clap::Parser;
use log::{debug, error, info, warn};
use snapcast::timesync::TimeSync;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{self, TcpStream};

use snapcast::codec::{Codec, Flac, Null, Wav};
use snapcast::messages::{self, Message};
use snapcast::player;
use snapcast::stream::AudioStream;
use snapcast::types::{self, TimeDiff, TimeStamp};

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Config {
    /// Snapserver host (<host|ip>[:<port=1704>])
    host: String,

    /// Instance id when running multiple instances on the same host
    #[arg(short, long, default_value = "1")]
    instance: u8,

    /// Unique host id, default is MAC address
    #[arg(long)]
    hostid: Option<String>,

    /// List PCM devices
    #[arg(short, long = "list")]
    list_devices: bool,

    /// Index or name of the PCM device
    #[arg(short, long)]
    soundcard: Option<String>,

    /// log filter for the env_logger
    #[arg(long, default_value = "info")]
    logfilter: String,
}

struct Snapclient {
    config: Config,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let config = Config::parse();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(&config.logfilter))
        .init();

    if config.list_devices {
        player::Player::print_devices();
        return Ok(());
    }

    let git_hash: &'static str = env!("GIT_HASH", "unknown");
    info!(
        "Version {}, revision {}",
        env!("CARGO_PKG_VERSION"),
        &git_hash[..8]
    );

    let snapclient = Snapclient::new(config);
    while let Err(e) = snapclient.connect().await {
        error!("Error: {}", e);
        // if let Some(io_error) = e.downcast_ref::<io::Error>() {
        //     info!("io error: {}", io_error.kind());
        //     match io_error.kind() {
        //         ErrorKind::ConnectionRefused => {
        //             info!("Connection refused");
        //         }
        //         _ => {
        //             info!("Other error");
        //         }
        //     }
        // }
        tokio::time::sleep(Duration::from_millis(1000)).await;
    }
    Ok(())
}

impl Snapclient {
    fn new(config: Config) -> Self {
        Snapclient { config }
    }

    async fn send<T: Message>(write_stream: &mut OwnedWriteHalf, message: &mut T) {
        let msg: Vec<u8> = message.serialize();
        write_stream
            .write_all(&msg)
            .await
            .expect("Failed to write message");
    }

    async fn sync_time(mut write_stream: OwnedWriteHalf) -> Result<()> {
        let mut id = 0;
        loop {
            let mut time = messages::Time::new();
            time.base.id = id;
            id += 1;
            debug!("Sending Time message: {:?}", time);
            Snapclient::send(&mut write_stream, &mut time).await;
            let sleep_ms = if id < 20 { 50 } else { 1000 };
            tokio::time::sleep(Duration::from_millis(sleep_ms)).await;
        }
    }

    async fn reader(&self, mut read_stream: OwnedReadHalf) -> Result<()> {
        let timesync = Arc::new(Mutex::new(TimeSync::new()));
        let mut audiostream = Arc::new(Mutex::new(AudioStream::new(
            types::SampleFormat::default(),
            Arc::clone(&timesync),
        )));
        let mut player = player::Player::new(&self.config.soundcard);

        // Read incoming messages in a loop
        let mut base_buffer: [u8; 26] = [0; 26];
        let mut buffer = Vec::new();
        let mut codec: Box<dyn Codec> = Box::new(Null);
        // let mut player = player::Player::new();
        loop {
            // Read the base message first
            read_stream.read_exact(&mut base_buffer).await?;
            let mut base_message = messages::BaseMessage::deserialize(&base_buffer);
            base_message.received = TimeStamp::now();

            // Resize the buffer to the size of the incoming message and read the rest of the message
            buffer.resize(base_message.size as usize, 0);
            read_stream.read_exact(&mut buffer).await?;
            match base_message.msgtype {
                messages::MessageType::CodecHeader => {
                    let codec_header = messages::CodecHeader::deserialize(base_message, &buffer);
                    // debug!("Received CodecHeader message: {:?}", codec_header);
                    match codec_header.codec.as_str() {
                        "pcm" => {
                            codec = Box::new(Wav::from_header(codec_header).unwrap());
                            info!("{}", codec);
                            audiostream = Arc::new(Mutex::new(AudioStream::new(
                                codec.as_ref().get_sampleformat(),
                                Arc::clone(&timesync),
                            )));
                            player.play(Arc::clone(&audiostream));
                        }
                        "flac" => {
                            codec = Box::new(Flac::from_header(codec_header).unwrap());
                            info!("{}", codec);
                            audiostream = Arc::new(Mutex::new(AudioStream::new(
                                codec.as_ref().get_sampleformat(),
                                Arc::clone(&timesync),
                            )));
                            player.play(Arc::clone(&audiostream));
                        }
                        "null" => {
                            codec = Box::new(Null::new());
                            info!("{}", codec);
                            audiostream = Arc::new(Mutex::new(AudioStream::new(
                                codec.as_ref().get_sampleformat(),
                                Arc::clone(&timesync),
                            )));
                            player.play(Arc::clone(&audiostream));
                        }
                        "ogg" => warn!("ogg not implemented"),
                        "opus" => warn!("opus not implemented"),
                        _ => error!("Unknown codec: {}", codec_header.codec),
                    }
                }
                messages::MessageType::WireChunk => {
                    let wire_chunk = messages::WireChunk::deserialize(base_message, &buffer);
                    if let Some(pcm_chunk) = codec.decode(wire_chunk) {
                        let mut audiostream = audiostream.lock().unwrap();
                        audiostream.add(pcm_chunk);
                    }
                }
                messages::MessageType::ServerSettings => {
                    let server_settings =
                        messages::ServerSettings::deserialize(base_message, &buffer);
                    info!("ServerSettings - {}", server_settings);
                    let vol = server_settings.volume as i16;
                    player
                        .volume
                        .store(if server_settings.muted { -vol } else { vol }, Relaxed);
                }
                messages::MessageType::Time => {
                    let time_message = messages::Time::deserialize(base_message, &buffer);
                    let latency_c2s = TimeDiff::from_timestamp(time_message.latency);
                    let latency_s2c = time_message.base.received - time_message.base.sent;
                    debug!("Received Time message: {:?}", time_message);
                    debug!(
                        "Latency c2s: {}, s2c: {}, diff: {}",
                        latency_c2s,
                        latency_s2c,
                        latency_c2s - latency_s2c
                    );
                    timesync.lock().unwrap().add(&latency_c2s, &latency_s2c);
                }
                messages::MessageType::Hello => {
                    let hello_message = messages::Hello::deserialize(base_message, &buffer);
                    debug!("Received Hello message: {:?}", hello_message);
                }
                messages::MessageType::ClientInfo => {
                    let client_info = messages::ClientInfo::deserialize(base_message, &buffer);
                    debug!("Received ClientInfo message: {:?}", client_info);
                }
                messages::MessageType::Error => {
                    let error_message = messages::ErrorMessage::deserialize(base_message, &buffer);
                    debug!("Received Error message: {:?}", error_message);
                }
                _ => {
                    debug!("Received other message type: {:?}", base_message.msgtype);
                }
            }
        }
    }

    /// Connects to the Snapcast server at the given host and port, sends a Hello message, and listens for incoming messages.
    pub async fn connect(&self) -> anyhow::Result<()> {
        let mac = mac_address::get_mac_address()?.unwrap().to_string();
        let hostid = self.config.hostid.clone().unwrap_or(mac.clone());

        let mut host = self.config.host.clone();
        if !host.contains(":") {
            host += ":1704";
        }

        info!("Resolving host IP for: {}", self.config.host);
        let Some(addr) = net::lookup_host(&host).await?.next() else {
            bail!("Failed to resolve host '{}'", host);
        };

        info!("Connecting to host: {}, port: {}", addr.ip(), addr.port());
        let stream = TcpStream::connect(addr).await?;
        info!("Connected to {}", self.config.host);

        let (read_stream, mut write_stream) = stream.into_split();
        let mut hello = messages::Hello::new(
        serde_json::json!({"Arch": std::env::consts::ARCH, "Auth": {"param": "YmFkYWl4OnBhc3N3ZA==", "scheme": "Basic"}, "ClientName": "Snapclient-rust", "HostName": hostname::get().unwrap().to_str(), "ID": hostid, "Instance": self.config.instance , "MAC": mac, "OS": std::env::consts::OS, "SnapStreamProtocolVersion": 2, "Version": env!("CARGO_PKG_VERSION")}).to_string().as_str(),
    );
        debug!("Sending Hello message: {:?}", hello);
        Snapclient::send(&mut write_stream, &mut hello).await;

        // for _i in 0..20 {
        //     let mut time = messages::Time::new();
        //     debug!("Sending Time message: {:?}", time);
        //     send(&mut write_stream, &mut time).await;
        //     tokio::time::sleep(Duration::from_millis(10)).await;
        // }

        tokio::spawn(async move {
            Snapclient::sync_time(write_stream)
                .await
                .expect("Sync time failed");
        });

        self.reader(read_stream).await?;
        Ok(())
    }
}
