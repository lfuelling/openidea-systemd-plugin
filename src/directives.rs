//! Documentation, sections, specifiers and value metadata for systemd files.

use crate::directives_data::{DIRECTIVES, RawDirective};

pub const DOCS_BASE: &str = "https://www.freedesktop.org/software/systemd/man/latest";

#[derive(Clone, Copy, Debug)]
pub struct SectionInfo {
    pub name: &'static str,
    pub man: &'static str,
    pub summary: &'static str,
    /// `unit`, `network`, `link` or `netdev`.
    pub file_kinds: &'static [&'static str],
    /// Unit types this section belongs to; empty means all/any.
    pub unit_types: &'static [&'static str],
}

macro_rules! net_section {
    ($kind:literal, $man:literal, $name:literal) => {
        SectionInfo {
            name: $name,
            man: $man,
            summary: "Configuration section for systemd network configuration.",
            file_kinds: &[$kind],
            unit_types: &[],
        }
    };
}

pub static SECTIONS: &[SectionInfo] = &[
    SectionInfo {
        name: "Unit",
        man: "systemd.unit",
        summary: "Generic unit settings: description, documentation, dependencies, conditions and assertions.",
        file_kinds: &["unit"],
        unit_types: &[],
    },
    SectionInfo {
        name: "Install",
        man: "systemd.unit",
        summary: "Installation information used by `systemctl enable` and `systemctl disable`.",
        file_kinds: &["unit"],
        unit_types: &[],
    },
    SectionInfo {
        name: "Service",
        man: "systemd.service",
        summary: "Service-specific settings such as `Type=`, `ExecStart=`, `Restart=` and execution environment.",
        file_kinds: &["unit"],
        unit_types: &["service"],
    },
    SectionInfo {
        name: "Socket",
        man: "systemd.socket",
        summary: "Socket activation settings: `Listen*`, `Accept=`, `Service=` and socket options.",
        file_kinds: &["unit"],
        unit_types: &["socket"],
    },
    SectionInfo {
        name: "Timer",
        man: "systemd.timer",
        summary: "Timer settings: `OnCalendar=`, `OnBootSec=`, `Unit=` and accuracy options.",
        file_kinds: &["unit"],
        unit_types: &["timer"],
    },
    SectionInfo {
        name: "Mount",
        man: "systemd.mount",
        summary: "Mount unit settings: `What=`, `Where=`, `Options=` and mount options.",
        file_kinds: &["unit"],
        unit_types: &["mount"],
    },
    SectionInfo {
        name: "Automount",
        man: "systemd.automount",
        summary: "Automount unit settings: `Where=`, `DirectoryMode=` and automount options.",
        file_kinds: &["unit"],
        unit_types: &["automount"],
    },
    SectionInfo {
        name: "Swap",
        man: "systemd.swap",
        summary: "Swap unit settings: `What=`, `Priority=` and swap options.",
        file_kinds: &["unit"],
        unit_types: &["swap"],
    },
    SectionInfo {
        name: "Path",
        man: "systemd.path",
        summary: "Path unit settings: watched paths (`PathExists=`, `PathChanged=`, …) and `Unit=`.",
        file_kinds: &["unit"],
        unit_types: &["path"],
    },
    SectionInfo {
        name: "Target",
        man: "systemd.target",
        summary: "Target units group other units; they normally only use `[Unit]` and `[Install]`.",
        file_kinds: &["unit"],
        unit_types: &["target"],
    },
    SectionInfo {
        name: "Slice",
        man: "systemd.slice",
        summary: "Slice unit settings for resource control and concurrency limits.",
        file_kinds: &["unit"],
        unit_types: &["slice"],
    },
    SectionInfo {
        name: "Scope",
        man: "systemd.scope",
        summary: "Scope unit settings for externally created processes.",
        file_kinds: &["unit"],
        unit_types: &["scope"],
    },
    SectionInfo {
        name: "Device",
        man: "systemd.device",
        summary: "Device units are usually generated from udev; this section is rarely used.",
        file_kinds: &["unit"],
        unit_types: &["device"],
    },
    // systemd.network(5)
    net_section!("network", "systemd.network", "Match"),
    net_section!("network", "systemd.network", "Link"),
    net_section!("network", "systemd.network", "SR-IOV"),
    net_section!("network", "systemd.network", "Network"),
    net_section!("network", "systemd.network", "Address"),
    net_section!("network", "systemd.network", "Neighbor"),
    net_section!("network", "systemd.network", "IPv6AddressLabel"),
    net_section!("network", "systemd.network", "RoutingPolicyRule"),
    net_section!("network", "systemd.network", "NextHop"),
    net_section!("network", "systemd.network", "Route"),
    net_section!("network", "systemd.network", "DHCPv4"),
    net_section!("network", "systemd.network", "DHCPv6"),
    net_section!("network", "systemd.network", "DHCPPrefixDelegation"),
    net_section!("network", "systemd.network", "IPv6AcceptRA"),
    net_section!("network", "systemd.network", "DHCPRelay"),
    net_section!("network", "systemd.network", "DHCPServer"),
    net_section!("network", "systemd.network", "DHCPServerStaticLease"),
    net_section!("network", "systemd.network", "IPv6SendRA"),
    net_section!("network", "systemd.network", "IPv6Prefix"),
    net_section!("network", "systemd.network", "IPv6RoutePrefix"),
    net_section!("network", "systemd.network", "IPv6PREF64Prefix"),
    net_section!("network", "systemd.network", "Bridge"),
    net_section!("network", "systemd.network", "BridgeFDB"),
    net_section!("network", "systemd.network", "BridgeMDB"),
    net_section!("network", "systemd.network", "LLDP"),
    net_section!("network", "systemd.network", "CAN"),
    net_section!("network", "systemd.network", "IPoIB"),
    net_section!("network", "systemd.network", "QDisc"),
    net_section!("network", "systemd.network", "NetworkEmulator"),
    net_section!("network", "systemd.network", "TokenBucketFilter"),
    net_section!("network", "systemd.network", "PIE"),
    net_section!("network", "systemd.network", "FlowQueuePIE"),
    net_section!("network", "systemd.network", "StochasticFairBlue"),
    net_section!("network", "systemd.network", "StochasticFairnessQueueing"),
    net_section!("network", "systemd.network", "BFIFO"),
    net_section!("network", "systemd.network", "PFIFO"),
    net_section!("network", "systemd.network", "PFIFOHeadDrop"),
    net_section!("network", "systemd.network", "PFIFOFast"),
    net_section!("network", "systemd.network", "CAKE"),
    net_section!("network", "systemd.network", "ControlledDelay"),
    net_section!("network", "systemd.network", "DeficitRoundRobinScheduler"),
    net_section!(
        "network",
        "systemd.network",
        "DeficitRoundRobinSchedulerClass"
    ),
    net_section!(
        "network",
        "systemd.network",
        "EnhancedTransmissionSelection"
    ),
    net_section!("network", "systemd.network", "GenericRandomEarlyDetection"),
    net_section!("network", "systemd.network", "FairQueueingControlledDelay"),
    net_section!("network", "systemd.network", "FairQueueing"),
    net_section!("network", "systemd.network", "TrivialLinkEqualizer"),
    net_section!("network", "systemd.network", "HierarchyTokenBucket"),
    net_section!("network", "systemd.network", "HierarchyTokenBucketClass"),
    net_section!("network", "systemd.network", "ClassfulMultiQueueing"),
    net_section!("network", "systemd.network", "BandMultiQueueing"),
    net_section!("network", "systemd.network", "HeavyHitterFilter"),
    net_section!("network", "systemd.network", "QuickFairQueueing"),
    net_section!("network", "systemd.network", "QuickFairQueueingClass"),
    net_section!("network", "systemd.network", "BridgeVLAN"),
    net_section!("network", "systemd.network", "MobileNetwork"),
    // systemd.link(5)
    net_section!("link", "systemd.link", "Match"),
    net_section!("link", "systemd.link", "Link"),
    net_section!("link", "systemd.link", "SR-IOV"),
    net_section!("link", "systemd.link", "EnergyEfficientEthernet"),
    // systemd.netdev(5)
    net_section!("netdev", "systemd.netdev", "Match"),
    net_section!("netdev", "systemd.netdev", "NetDev"),
    net_section!("netdev", "systemd.netdev", "Bridge"),
    net_section!("netdev", "systemd.netdev", "VLAN"),
    net_section!("netdev", "systemd.netdev", "MACVLAN"),
    net_section!("netdev", "systemd.netdev", "MACVTAP"),
    net_section!("netdev", "systemd.netdev", "IPVLAN"),
    net_section!("netdev", "systemd.netdev", "IPVTAP"),
    net_section!("netdev", "systemd.netdev", "VXLAN"),
    net_section!("netdev", "systemd.netdev", "GENEVE"),
    net_section!("netdev", "systemd.netdev", "HSR"),
    net_section!("netdev", "systemd.netdev", "BareUDP"),
    net_section!("netdev", "systemd.netdev", "L2TP"),
    net_section!("netdev", "systemd.netdev", "L2TPSession"),
    net_section!("netdev", "systemd.netdev", "MACsec"),
    net_section!("netdev", "systemd.netdev", "MACsecReceiveChannel"),
    net_section!("netdev", "systemd.netdev", "MACsecTransmitAssociation"),
    net_section!("netdev", "systemd.netdev", "MACsecReceiveAssociation"),
    net_section!("netdev", "systemd.netdev", "Tunnel"),
    net_section!("netdev", "systemd.netdev", "FooOverUDP"),
    net_section!("netdev", "systemd.netdev", "Peer"),
    net_section!("netdev", "systemd.netdev", "VXCAN"),
    net_section!("netdev", "systemd.netdev", "Tun"),
    net_section!("netdev", "systemd.netdev", "Tap"),
    net_section!("netdev", "systemd.netdev", "WireGuard"),
    net_section!("netdev", "systemd.netdev", "WireGuardPeer"),
    net_section!("netdev", "systemd.netdev", "Bond"),
    net_section!("netdev", "systemd.netdev", "Xfrm"),
    net_section!("netdev", "systemd.netdev", "VRF"),
    net_section!("netdev", "systemd.netdev", "BatmanAdvanced"),
    net_section!("netdev", "systemd.netdev", "IPoIB"),
    net_section!("netdev", "systemd.netdev", "WLAN"),
];

pub fn section_info(name: &str, file_kind: &str) -> Option<&'static SectionInfo> {
    let mut fallback = None;
    for info in SECTIONS {
        if info.name.eq_ignore_ascii_case(name) {
            if info.file_kinds.contains(&file_kind) {
                return Some(info);
            }
            fallback.get_or_insert(info);
        }
    }
    fallback
}

pub fn section_known(name: &str, file_kind: &str) -> bool {
    SECTIONS
        .iter()
        .any(|info| info.name.eq_ignore_ascii_case(name) && info.file_kinds.contains(&file_kind))
}

pub fn sections_for_kind(file_kind: &str) -> Vec<&'static SectionInfo> {
    SECTIONS
        .iter()
        .filter(|info| info.file_kinds.contains(&file_kind))
        .collect()
}

pub fn similar_section(name: &str, file_kind: &str) -> Option<&'static str> {
    if name.len() < 3 || name.len() > 128 {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let mut best: Option<(&'static str, usize)> = None;
    for info in SECTIONS
        .iter()
        .filter(|i| i.file_kinds.contains(&file_kind))
    {
        let candidate = info.name.to_ascii_lowercase();
        if candidate.len().abs_diff(lower.len()) > 2 {
            continue;
        }
        let distance = edit_distance(&lower, &candidate);
        if distance <= 2 && best.is_none_or(|(_, d)| distance < d) {
            best = Some((info.name, distance));
        }
    }
    best.map(|(name, _)| name)
}

pub fn section_markdown(info: &SectionInfo) -> String {
    format!(
        "### `[{}]`\n\n{}\n\n[{}]({}/{}.html)\n",
        info.name,
        info.summary,
        man_label(info.man),
        DOCS_BASE,
        info.man
    )
}

pub fn man_label(man: &str) -> &str {
    match man {
        "systemd.unit" => "systemd.unit(5)",
        "systemd.service" => "systemd.service(5)",
        "systemd.socket" => "systemd.socket(5)",
        "systemd.timer" => "systemd.timer(5)",
        "systemd.mount" => "systemd.mount(5)",
        "systemd.automount" => "systemd.automount(5)",
        "systemd.swap" => "systemd.swap(5)",
        "systemd.path" => "systemd.path(5)",
        "systemd.target" => "systemd.target(5)",
        "systemd.slice" => "systemd.slice(5)",
        "systemd.scope" => "systemd.scope(5)",
        "systemd.device" => "systemd.device(5)",
        "systemd.exec" => "systemd.exec(5)",
        "systemd.kill" => "systemd.kill(5)",
        "systemd.resource-control" => "systemd.resource-control(5)",
        "systemd.network" => "systemd.network(5)",
        "systemd.link" => "systemd.link(5)",
        "systemd.netdev" => "systemd.netdev(5)",
        _ => "systemd.directives(7)",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueKind {
    String,
    Boolean,
    Integer,
    TimeSpan,
    ByteSize,
    Percent,
    Umask,
    Signal,
    Enum(&'static [&'static str]),
    EnumPrefix(&'static [&'static str]),
    UnitList,
    TargetList,
    UnitName,
    AliasList,
    Path,
    PathList,
    Command,
}

pub const BOOLEAN_VALUES: &[&str] = &["yes", "no", "true", "false", "on", "off", "1", "0"];

const TYPE_VALUES: &[&str] = &[
    "simple",
    "exec",
    "forking",
    "oneshot",
    "dbus",
    "notify",
    "notify-reload",
    "idle",
];
const RESTART_VALUES: &[&str] = &[
    "no",
    "on-success",
    "on-failure",
    "on-abnormal",
    "on-watchdog",
    "on-abort",
    "always",
];
const KILL_MODE_VALUES: &[&str] = &["control-group", "mixed", "process", "none"];
const JOB_MODE_VALUES: &[&str] = &[
    "fail",
    "replace",
    "replace-irreversibly",
    "isolate",
    "ignore-dependencies",
    "ignore-requirements",
    "flush",
];
const FAILURE_ACTION_VALUES: &[&str] = &[
    "none",
    "reboot",
    "reboot-force",
    "reboot-immediate",
    "soft-reboot",
    "soft-reboot-force",
    "poweroff",
    "poweroff-force",
    "poweroff-immediate",
    "halt",
    "halt-force",
    "halt-immediate",
    "exit",
    "exit-force",
    "kexec",
    "kexec-force",
];
const SUCCESS_ACTION_VALUES: &[&str] = &[
    "none",
    "reboot",
    "reboot-force",
    "reboot-immediate",
    "soft-reboot",
    "soft-reboot-force",
    "poweroff",
    "poweroff-force",
    "poweroff-immediate",
    "halt",
    "halt-force",
    "halt-immediate",
    "exit",
    "exit-force",
    "kexec",
    "kexec-force",
];
const TIMEOUT_FAILURE_VALUES: &[&str] = &["terminate", "kill", "abort"];
const NOTIFY_ACCESS_VALUES: &[&str] = &["none", "main", "exec", "all"];
const PROTECT_SYSTEM_VALUES: &[&str] = &["no", "yes", "full", "strict", "true", "false"];
const PROTECT_HOME_VALUES: &[&str] = &["no", "yes", "read-only", "tmpfs", "true", "false"];
const PROTECT_PROC_VALUES: &[&str] = &["no", "invisible", "ptraceable", "default"];
const PROC_SUBSET_VALUES: &[&str] = &["all", "pid"];
const OOM_POLICY_VALUES: &[&str] = &["continue", "stop", "kill"];
const STANDARD_OUTPUT_VALUES: &[&str] = &[
    "inherit",
    "null",
    "tty",
    "journal",
    "kmsg",
    "journal-or-kmsg",
    "journal+console",
    "kmsg+console",
    "file",
    "append",
    "truncate",
    "socket",
    "broker",
    "broker-log",
];
const STANDARD_INPUT_VALUES: &[&str] = &[
    "null",
    "tty",
    "tty-force",
    "tty-fail",
    "tty-graceful",
    "input",
    "socket",
    "fd",
    "data",
    "file",
    "broker",
    "broker-log",
    "inherit",
];
const RUNTIME_PRESERVE_VALUES: &[&str] = &["no", "yes", "restart"];
const COLLECT_MODE_VALUES: &[&str] = &["inactive", "inactive-or-failed"];
const EXIT_TYPE_VALUES: &[&str] = &["main", "cgroup"];
const RESTART_MODE_VALUES: &[&str] = &["normal", "direct", "debug"];
const BIND_IPV6_VALUES: &[&str] = &["default", "both", "ipv6-only"];
const NETWORK_DHCP_VALUES: &[&str] = &["yes", "no", "ipv4", "ipv6"];
const LINK_LOCAL_VALUES: &[&str] = &["yes", "no", "ipv4", "ipv6", "fallback"];
const ACTIVATION_POLICY_VALUES: &[&str] = &["up", "always-up", "manual", "always-down", "down"];
const IP_FORWARD_VALUES: &[&str] = &[
    "yes", "no", "true", "false", "on", "off", "1", "0", "ipv4", "ipv6", "both",
];
const USE_DOMAINS_VALUES: &[&str] = &["yes", "no", "true", "false", "on", "off", "1", "0", "route"];
const WITHOUT_RA_VALUES: &[&str] = &["no", "solicit", "information-request"];
const WLAN_TYPE_VALUES: &[&str] = &[
    "ad-hoc",
    "station",
    "ap",
    "ap-vlan",
    "wds",
    "monitor",
    "mesh-point",
    "p2p-client",
    "p2p-go",
    "p2p-device",
    "ocb",
    "nan",
    "nan-data",
    "pd",
];
const ROUTE_TYPE_VALUES: &[&str] = &[
    "unicast",
    "local",
    "broadcast",
    "anycast",
    "multicast",
    "blackhole",
    "unreachable",
    "prohibit",
    "throw",
    "nat",
    "xresolve",
];
const ROUTING_POLICY_RULE_TYPE_VALUES: &[&str] = &[
    "table",
    "goto",
    "nop",
    "blackhole",
    "unreachable",
    "prohibit",
];

pub fn value_kind(name: &str) -> ValueKind {
    match name {
        // Service process management
        "Type" => ValueKind::Enum(TYPE_VALUES),
        "ExitType" => ValueKind::Enum(EXIT_TYPE_VALUES),
        "Restart" => ValueKind::Enum(RESTART_VALUES),
        "RestartMode" => ValueKind::Enum(RESTART_MODE_VALUES),
        "KillMode" => ValueKind::Enum(KILL_MODE_VALUES),
        "NotifyAccess" => ValueKind::Enum(NOTIFY_ACCESS_VALUES),
        "OOMPolicy" => ValueKind::Enum(OOM_POLICY_VALUES),
        "RuntimeDirectoryPreserve" => ValueKind::Enum(RUNTIME_PRESERVE_VALUES),
        "CollectMode" => ValueKind::Enum(COLLECT_MODE_VALUES),
        "TimeoutStartFailureMode" | "TimeoutStopFailureMode" => {
            ValueKind::Enum(TIMEOUT_FAILURE_VALUES)
        }
        "FailureAction" | "JobTimeoutAction" => ValueKind::Enum(FAILURE_ACTION_VALUES),
        "SuccessAction" => ValueKind::Enum(SUCCESS_ACTION_VALUES),
        "OnFailureJobMode" | "JobMode" | "OnSuccessJobMode" => ValueKind::Enum(JOB_MODE_VALUES),
        "StandardOutput" | "StandardError" => ValueKind::EnumPrefix(STANDARD_OUTPUT_VALUES),
        "StandardInput" => ValueKind::EnumPrefix(STANDARD_INPUT_VALUES),
        "ProtectSystem" => ValueKind::Enum(PROTECT_SYSTEM_VALUES),
        "ProtectHome" => ValueKind::Enum(PROTECT_HOME_VALUES),
        "ProtectProc" => ValueKind::Enum(PROTECT_PROC_VALUES),
        "ProcSubset" => ValueKind::Enum(PROC_SUBSET_VALUES),
        "BindIPv6Only" => ValueKind::Enum(BIND_IPV6_VALUES),
        "DHCP" => ValueKind::Enum(NETWORK_DHCP_VALUES),
        "LinkLocalAddressing" => ValueKind::Enum(LINK_LOCAL_VALUES),
        "ManagedOOMSwap" => ValueKind::Enum(&["auto", "kill"]),
        "ManagedOOMPreference" => ValueKind::Enum(&["none", "avoid", "omit"]),
        "ActivationPolicy" => ValueKind::Enum(ACTIVATION_POLICY_VALUES),
        "IPForward" | "IPMasquerade" => ValueKind::Enum(IP_FORWARD_VALUES),
        "UseDomains" => ValueKind::Enum(USE_DOMAINS_VALUES),
        "WithoutRA" => ValueKind::Enum(WITHOUT_RA_VALUES),

        // Booleans (explicit for common directives; the summary fallback covers more)
        "RemainAfterExit"
        | "GuessMainPID"
        | "DefaultDependencies"
        | "IgnoreOnIsolate"
        | "StopWhenUnneeded"
        | "RefuseManualStart"
        | "RefuseManualStop"
        | "AllowIsolate"
        | "SurviveFinalKillSignal"
        | "PrivateTmp"
        | "PrivateDevices"
        | "PrivateNetwork"
        | "PrivateUsers"
        | "PrivateMounts"
        | "PrivateIPC"
        | "ProtectClock"
        | "ProtectControlGroups"
        | "ProtectHostname"
        | "ProtectKernelLogs"
        | "ProtectKernelModules"
        | "ProtectKernelTunables"
        | "NoNewPrivileges"
        | "LockPersonality"
        | "MemoryDenyWriteExecute"
        | "RestrictRealtime"
        | "RestrictSUIDSGID"
        | "DynamicUser"
        | "SetLoginEnvironment"
        | "RemoveIPC"
        | "RootDirectoryStartOnly"
        | "PermissionsStartOnly"
        | "NonBlocking"
        | "SendSIGHUP"
        | "SendSIGKILL"
        | "Accept"
        | "PassCredentials"
        | "ReusePort"
        | "FreeBind"
        | "NoDelay"
        | "KeepAlive"
        | "WakeSystem"
        | "RemainAfterElapse"
        | "Persistent"
        | "FixedRandomDelay"
        | "MakeDirectory"
        | "SloppyOptions"
        | "LazyUnmount"
        | "ForceUnmount"
        | "ReadWriteOnly"
        | "IPv6AcceptRA"
        | "IPv6ProxyNDP"
        | "Multicast"
        | "AllMulticast"
        | "Unmanaged"
        | "Promiscuous"
        | "AutoNegotiation"
        | "ARP"
        | "ProxyARP"
        | "Independent"
        | "Enable"
        | "Isolated"
        | "FastLeave"
        | "HairpinMode"
        | "BroadcastFlooding"
        | "MulticastFlooding"
        | "UnicastFlooding"
        | "Learning"
        | "VLANFiltering"
        | "STP"
        | "IGMP"
        | "SendIGMP"
        | "NeighborSuppression"
        | "Flooding"
        | "ProxyARPWiFi"
        | "MulticastToUnicast"
        | "ConfigureWithoutCarrier"
        | "KeepMaster"
        | "UseDNS"
        | "UseNTP"
        | "UseHostname"
        | "UseRoutes"
        | "UseGateway"
        | "UseTimezone"
        | "UseMTU"
        | "UseCaptivePortal"
        | "EmitDNS"
        | "EmitNTP"
        | "EmitHostname"
        | "EmitDomains"
        | "EmitTimezone"
        | "EmitRouter"
        | "EmitPOP3"
        | "EmitSMTP"
        | "EmitLPR"
        | "EmitTime"
        | "DefaultRoute"
        | "Use6RD"
        | "UseDNSSEC"
        | "Assign"
        | "Required"
        | "Announce"
        | "RapidCommit" => ValueKind::Boolean,

        // Time spans
        "TimeoutStartSec"
        | "TimeoutStopSec"
        | "TimeoutSec"
        | "TimeoutAbortSec"
        | "TimeoutCleanSec"
        | "RuntimeMaxSec"
        | "RuntimeRandomizedExtraSec"
        | "WatchdogSec"
        | "RestartSec"
        | "RestartMaxDelaySec"
        | "StartLimitIntervalSec"
        | "JobTimeoutSec"
        | "OnActiveSec"
        | "OnBootSec"
        | "OnStartupSec"
        | "OnUnitActiveSec"
        | "OnUnitInactiveSec"
        | "AccuracySec"
        | "RandomizedDelaySec"
        | "TriggerLimitIntervalSec"
        | "CPUQuotaPeriodSec"
        | "TimerSlackNSec"
        | "LogRateLimitIntervalSec"
        | "MemoryPressureThresholdSec" => ValueKind::TimeSpan,

        // Byte sizes
        "MemoryMin"
        | "MemoryLow"
        | "MemoryHigh"
        | "MemoryMax"
        | "MemorySwapMax"
        | "MemoryZSwapMax"
        | "MemoryLimit"
        | "StartupMemoryLow"
        | "StartupMemoryHigh"
        | "StartupMemoryMax"
        | "DefaultMemoryMin"
        | "DefaultMemoryLow"
        | "DefaultMemoryMax"
        | "DefaultStartupMemoryLow"
        | "DefaultStartupMemoryHigh"
        | "DefaultStartupMemoryMax"
        | "RuntimeDirectorySize"
        | "RuntimeDirectoryInodesMax" => ValueKind::ByteSize,

        "CPUQuota" | "ManagedOOMMemoryPressureLimit" => ValueKind::Percent,

        "UMask"
        | "RuntimeDirectoryMode"
        | "StateDirectoryMode"
        | "CacheDirectoryMode"
        | "LogsDirectoryMode"
        | "ConfigurationDirectoryMode"
        | "DirectoryMode"
        | "SocketMode"
        | "DeviceMode"
        | "FileMode"
        | "FIFOMode" => ValueKind::Umask,

        "KillSignal" | "RestartKillSignal" | "FinalKillSignal" | "WatchdogSignal"
        | "ReloadSignal" => ValueKind::Signal,

        // Integers
        "Nice"
        | "OOMScoreAdjust"
        | "Backlog"
        | "MaxConnections"
        | "MaxConnectionsPerSource"
        | "FileDescriptorStoreMax"
        | "TriggerLimitBurst"
        | "RestartSteps"
        | "StartLimitBurst"
        | "Priority"
        | "IOWeight"
        | "CPUWeight"
        | "LogRateLimitBurst" => ValueKind::Integer,

        // Units and unit references
        "WantedBy" | "RequiredBy" | "UpheldBy" => ValueKind::TargetList,
        "After"
        | "Before"
        | "Requires"
        | "Requisite"
        | "Wants"
        | "BindsTo"
        | "PartOf"
        | "Upholds"
        | "Conflicts"
        | "OnFailure"
        | "OnSuccess"
        | "PropagatesReloadTo"
        | "PropagatesStopTo"
        | "ReloadPropagatedFrom"
        | "StopPropagatedFrom"
        | "JoinsNamespaceOf"
        | "Also"
        | "Sockets"
        | "Triggers"
        | "TriggeredBy"
        | "Following"
        | "BoundBy"
        | "ConsistsOf"
        | "RequisiteOf"
        | "ConflictedBy" => ValueKind::UnitList,
        "Alias" => ValueKind::AliasList,
        "Unit" | "Service" | "Slice" => ValueKind::UnitName,
        "WantsMountsFor" | "RequiresMountsFor" => ValueKind::PathList,

        // Paths and commands
        "WorkingDirectory"
        | "RootDirectory"
        | "RootImage"
        | "RootImageOptions"
        | "RootHash"
        | "RootHashSignature"
        | "RootVerity"
        | "RootVeritySignature"
        | "PIDFile"
        | "USBFunctionDescriptors"
        | "USBFunctionStrings"
        | "What"
        | "Where"
        | "PathExists"
        | "PathExistsGlob"
        | "PathChanged"
        | "PathModified"
        | "DirectoryNotEmpty"
        | "LoadCredential"
        | "LoadCredentialEncrypted"
        | "ImportCredential"
        | "SetCredential"
        | "SetCredentialEncrypted" => ValueKind::Path,
        "EnvironmentFile"
        | "BindPaths"
        | "BindReadOnlyPaths"
        | "ReadWritePaths"
        | "ReadOnlyPaths"
        | "InaccessiblePaths"
        | "ExecPaths"
        | "NoExecPaths"
        | "TemporaryFileSystem"
        | "MountImages"
        | "ExtensionImages"
        | "ExtensionDirectories" => ValueKind::PathList,
        "ExecStart" | "ExecStartPre" | "ExecStartPost" | "ExecCondition" | "ExecReload"
        | "ExecStop" | "ExecStopPost" | "ExecStopPre" => ValueKind::Command,

        _ => ValueKind::String,
    }
}

fn summary_is_boolean(summary: &str) -> bool {
    let lower = summary.to_ascii_lowercase();
    let first_sentence = lower.split(['.', ';']).next().unwrap_or(&lower);
    first_sentence.contains("boolean")
        && !first_sentence.contains(" or ")
        && !first_sentence.contains(", ")
}

/// Value kind of a directive, using its section/man-page metadata to
/// disambiguate names such as `Type=` and `Broadcast=`. Falls back to the
/// generated man-page summary for simple boolean directives.
pub fn value_kind_for(directive: &RawDirective) -> ValueKind {
    value_kind_for_directive(directive, None, None)
}

pub fn value_kind_for_directive(
    directive: &RawDirective,
    section: Option<&str>,
    file_kind: Option<&str>,
) -> ValueKind {
    let kind_matches = file_kind.is_none_or(|kind| directive_matches_kind(directive, kind));
    let in_section = |target: &str| match section {
        Some(section) => section.eq_ignore_ascii_case(target),
        None => directive
            .sections
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(target)),
    };
    match directive.name {
        "Type" => {
            if !kind_matches {
                ValueKind::String
            } else if in_section("Service") && directive.man == "systemd.service" {
                ValueKind::Enum(TYPE_VALUES)
            } else if in_section("WLAN") {
                ValueKind::Enum(WLAN_TYPE_VALUES)
            } else if in_section("Route") {
                ValueKind::Enum(ROUTE_TYPE_VALUES)
            } else if in_section("RoutingPolicyRule") {
                ValueKind::Enum(ROUTING_POLICY_RULE_TYPE_VALUES)
            } else {
                ValueKind::String
            }
        }
        "Broadcast" => {
            if kind_matches && in_section("Socket") && directive.man == "systemd.socket" {
                ValueKind::Boolean
            } else {
                ValueKind::String
            }
        }
        "IgnoreCarrierLoss"
        | "RequiredForOnline"
        | "WakeOnLan"
        | "SendOption"
        | "IOReadBandwidthMax"
        | "IOWriteBandwidthMax" => ValueKind::String,
        _ => {
            let kind = value_kind(directive.name);
            if kind == ValueKind::String && summary_is_boolean(directive.summary) {
                ValueKind::Boolean
            } else {
                kind
            }
        }
    }
}

/// Value kind for a directive name in a specific section and file kind.
pub fn value_kind_in_section(name: &str, section: &str, file_kind: &str) -> ValueKind {
    if let Some(directive) = find_directive_for_kind(name, Some(section), file_kind) {
        return value_kind_for_directive(directive, Some(section), Some(file_kind));
    }
    if let Some(directive) = find_directive_for_kind(name, None, file_kind) {
        return value_kind_for_directive(directive, Some(section), Some(file_kind));
    }
    if let Some(directive) = find_directive(name, Some(section)) {
        return value_kind_for_directive(directive, Some(section), Some(file_kind));
    }
    value_kind(name)
}

/// Human-readable description of a value kind, used in hover and completion.
pub fn kind_label(kind: ValueKind) -> String {
    match kind {
        ValueKind::String => "string".into(),
        ValueKind::Boolean => "boolean (`yes`/`no`, `true`/`false`, `on`/`off`, `1`/`0`)".into(),
        ValueKind::Integer => "integer".into(),
        ValueKind::TimeSpan => "time span (for example `30s`, `5min`, `1h 30min`)".into(),
        ValueKind::ByteSize => "byte size (for example `64M`, `1G`, `50%`, `infinity`)".into(),
        ValueKind::Percent => "percentage".into(),
        ValueKind::Umask => "file mode in octal (for example `0755`)".into(),
        ValueKind::Signal => "signal name or number (for example `SIGTERM`)".into(),
        ValueKind::Enum(choices) | ValueKind::EnumPrefix(choices) => {
            format!(
                "one of {}",
                choices
                    .iter()
                    .map(|c| format!("`{c}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
        ValueKind::UnitList => "space-separated unit names".into(),
        ValueKind::TargetList => "space-separated target unit names".into(),
        ValueKind::UnitName => "a unit name".into(),
        ValueKind::AliasList => "space-separated alias unit names".into(),
        ValueKind::Path => "a file system path".into(),
        ValueKind::PathList => "space-separated file system paths".into(),
        ValueKind::Command => "a command line (absolute path plus arguments)".into(),
    }
}

pub fn directive_repeatable(name: &str) -> bool {
    if name.starts_with("Exec") || name.starts_with("Condition") || name.starts_with("Assert") {
        return true;
    }
    matches!(
        name,
        "Environment"
            | "EnvironmentFile"
            | "PassEnvironment"
            | "UnsetEnvironment"
            | "Documentation"
            | "Wants"
            | "Requires"
            | "Requisite"
            | "BindsTo"
            | "PartOf"
            | "Upholds"
            | "Conflicts"
            | "Before"
            | "After"
            | "OnFailure"
            | "OnSuccess"
            | "PropagatesReloadTo"
            | "PropagatesStopTo"
            | "ReloadPropagatedFrom"
            | "StopPropagatedFrom"
            | "JoinsNamespaceOf"
            | "RequiresMountsFor"
            | "WantsMountsFor"
            | "Alias"
            | "WantedBy"
            | "RequiredBy"
            | "UpheldBy"
            | "Also"
            | "Sockets"
            | "ListenStream"
            | "ListenDatagram"
            | "ListenSequentialPacket"
            | "ListenFIFO"
            | "ListenSpecial"
            | "ListenNetlink"
            | "ListenMessageQueue"
            | "ListenUSBFunction"
            | "Symlinks"
            | "BindPaths"
            | "BindReadOnlyPaths"
            | "ReadWritePaths"
            | "ReadOnlyPaths"
            | "InaccessiblePaths"
            | "ExecPaths"
            | "NoExecPaths"
            | "TemporaryFileSystem"
            | "MountImages"
            | "ExtensionImages"
            | "ExtensionDirectories"
            | "LoadCredential"
            | "LoadCredentialEncrypted"
            | "ImportCredential"
            | "SetCredential"
            | "SetCredentialEncrypted"
            | "RuntimeDirectory"
            | "StateDirectory"
            | "CacheDirectory"
            | "LogsDirectory"
            | "ConfigurationDirectory"
            | "SystemCallLog"
            | "RestrictNetworkInterfaces"
            | "LogExtraFields"
            | "IODeviceWeight"
            | "IODeviceLatencyTargetSec"
            | "IOReadBandwidthMax"
            | "IOWriteBandwidthMax"
            | "IOReadIOPSMax"
            | "IOWriteIOPSMax"
            | "OnCalendar"
            | "OnActiveSec"
            | "OnBootSec"
            | "OnStartupSec"
            | "OnUnitActiveSec"
            | "OnUnitInactiveSec"
            | "OnClockChange"
            | "OnTimezoneChange"
            | "SystemCallFilter"
            | "SystemCallArchitectures"
            | "RestrictAddressFamilies"
            | "CapabilityBoundingSet"
            | "AmbientCapabilities"
            | "SupplementaryGroups"
            | "DeviceAllow"
            | "IPAddressAllow"
            | "IPAddressDeny"
            | "NFTSet"
            | "SocketBindAllow"
            | "SocketBindDeny"
            | "Address"
            | "Route"
            | "RoutingPolicyRule"
            | "Rule"
            | "DNS"
            | "Domains"
            | "NTP"
            | "DHCPv4"
            | "DHCPv6"
            | "MultiPathRoute"
            | "SR-IOV"
            | "WireGuardPeer"
            | "AllowedIPs"
            | "AlternativeName"
            | "BSSID"
            | "Gateway"
            | "IPoIB"
            | "IPVLAN"
            | "IPVTAP"
            | "MACsec"
            | "MACVLAN"
            | "MACVTAP"
            | "ProxyNeighbor"
            | "QuantumBytes"
            | "SourceMACAddress"
            | "Tunnel"
            | "UnsetProperty"
            | "VLAN"
            | "VXLAN"
            | "Xfrm"
            | "Key"
            | "PresharedKey"
    )
}

/// File kind (`unit`, `network`, `link` or `netdev`) a directive entry belongs to.
pub fn directive_file_kind(directive: &RawDirective) -> Option<&'static str> {
    match directive.man {
        "systemd.network" => Some("network"),
        "systemd.link" => Some("link"),
        "systemd.netdev" => Some("netdev"),
        "systemd.unit"
        | "systemd.service"
        | "systemd.socket"
        | "systemd.timer"
        | "systemd.mount"
        | "systemd.automount"
        | "systemd.swap"
        | "systemd.path"
        | "systemd.target"
        | "systemd.slice"
        | "systemd.scope"
        | "systemd.device"
        | "systemd.exec"
        | "systemd.kill"
        | "systemd.resource-control" => Some("unit"),
        _ => None,
    }
}

fn directive_matches_kind(directive: &RawDirective, file_kind: &str) -> bool {
    directive_file_kind(directive).is_none_or(|kind| kind.eq_ignore_ascii_case(file_kind))
}

/// Section- and file-kind-aware repeatability check. Most repeatability is
/// keyed by directive name; in `.network`/`.link`/`.netdev` files every
/// `[Match]` key is a list match that systemd merges when the key is repeated
/// (`Name=`, `Driver=`, `MACAddress=`, conditions, …), so none of them is a
/// duplicate even when [`directive_repeatable`] does not list the name.
pub fn directive_repeatable_for_kind(name: &str, section: Option<&str>, file_kind: &str) -> bool {
    if matches!(file_kind, "network" | "link" | "netdev")
        && section.is_some_and(|section| section.eq_ignore_ascii_case("Match"))
    {
        return true;
    }
    directive_repeatable(name)
}

pub fn find_directive(name: &str, section: Option<&str>) -> Option<&'static RawDirective> {
    let mut fallback = None;
    for directive in DIRECTIVES.iter().filter(|d| d.name == name) {
        if let Some(section) = section
            && directive
                .sections
                .iter()
                .any(|s| s.eq_ignore_ascii_case(section))
        {
            return Some(directive);
        }
        fallback.get_or_insert(directive);
    }
    fallback
}

/// Find a directive entry for a specific file kind, preferring the entry that
/// matches `section` when given.
pub fn find_directive_for_kind(
    name: &str,
    section: Option<&str>,
    file_kind: &str,
) -> Option<&'static RawDirective> {
    DIRECTIVES.iter().find(|directive| {
        directive.name == name
            && directive_matches_kind(directive, file_kind)
            && section.is_none_or(|section| {
                directive
                    .sections
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(section))
            })
    })
}

pub fn directive_known(name: &str) -> bool {
    DIRECTIVES.iter().any(|d| d.name == name)
}

#[allow(dead_code)]
pub fn directive_sections(name: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for directive in DIRECTIVES.iter().filter(|d| d.name == name) {
        for section in directive.sections {
            if !out.contains(section) {
                out.push(*section);
            }
        }
    }
    out
}

#[allow(dead_code)]
pub fn directive_valid_in_section(name: &str, section: &str) -> bool {
    DIRECTIVES
        .iter()
        .any(|d| d.name == name && d.sections.iter().any(|s| s.eq_ignore_ascii_case(section)))
}

pub fn directive_sections_for_kind(name: &str, file_kind: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for directive in DIRECTIVES
        .iter()
        .filter(|d| d.name == name && directive_matches_kind(d, file_kind))
    {
        for section in directive.sections {
            if !out
                .iter()
                .any(|existing: &&str| existing.eq_ignore_ascii_case(section))
            {
                out.push(*section);
            }
        }
    }
    out
}

pub fn directive_valid_in_section_for_kind(name: &str, section: &str, file_kind: &str) -> bool {
    DIRECTIVES.iter().any(|d| {
        d.name == name
            && directive_matches_kind(d, file_kind)
            && d.sections.iter().any(|s| s.eq_ignore_ascii_case(section))
    })
}

/// All directives valid in a section, deduplicated by name.
pub fn directives_for_section(section: &str) -> Vec<&'static RawDirective> {
    let mut out: Vec<&'static RawDirective> = Vec::new();
    for directive in DIRECTIVES {
        if directive
            .sections
            .iter()
            .any(|s| s.eq_ignore_ascii_case(section))
            && !out.iter().any(|d| d.name == directive.name)
        {
            out.push(directive);
        }
    }
    out.sort_by_key(|d| d.name);
    out
}

/// All directives valid in a section for one file kind, deduplicated by name.
pub fn directives_for_section_for_kind(
    section: &str,
    file_kind: &str,
) -> Vec<&'static RawDirective> {
    let mut out: Vec<&'static RawDirective> = Vec::new();
    for directive in DIRECTIVES {
        if directive_matches_kind(directive, file_kind)
            && directive
                .sections
                .iter()
                .any(|s| s.eq_ignore_ascii_case(section))
            && !out.iter().any(|d| d.name == directive.name)
        {
            out.push(directive);
        }
    }
    out.sort_by_key(|d| d.name);
    out
}

pub fn similar_directive(name: &str) -> Option<&'static str> {
    if name.len() < 3 {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let mut best: Option<(&'static str, usize)> = None;
    for directive in DIRECTIVES {
        if directive.name.eq_ignore_ascii_case(name) {
            continue;
        }
        let candidate = directive.name.to_ascii_lowercase();
        if candidate.len().abs_diff(lower.len()) > 2 {
            continue;
        }
        let distance = edit_distance(&lower, &candidate);
        if distance <= 2 && best.is_none_or(|(_, d)| distance < d) {
            best = Some((directive.name, distance));
        }
    }
    best.map(|(name, _)| name)
}

pub fn directive_markdown(
    directive: &RawDirective,
    section: Option<&str>,
    kind: ValueKind,
) -> String {
    let mut out = format!("### `{}=`\n\n", directive.name);
    if !directive.summary.is_empty() {
        out.push_str(directive.summary);
        out.push_str("\n\n");
    }
    let sections = if let Some(section) = section
        && directive
            .sections
            .iter()
            .any(|s| s.eq_ignore_ascii_case(section))
    {
        vec![section]
    } else {
        directive.sections.to_vec()
    };
    out.push_str(&format!(
        "- **Section:** {}\n",
        sections
            .iter()
            .map(|s| format!("`[{s}]`"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    out.push_str(&format!("- **Value:** {}\n", kind_label(kind)));
    if !directive_repeatable(directive.name) {
        out.push_str("- **Repeatable:** no (an empty `Name=` resets it)\n");
    }
    out.push_str(&format!(
        "\n[{}]({}/{}.html#{}=)\n",
        man_label(directive.man),
        DOCS_BASE,
        directive.man,
        directive.name
    ));
    out
}

// ---------------------------------------------------------------------------
// Specifiers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct SpecifierInfo {
    pub code: char,
    pub name: &'static str,
    pub detail: &'static str,
}

pub static SPECIFIERS: &[SpecifierInfo] = &[
    SpecifierInfo {
        code: 'a',
        name: "Architecture",
        detail: "Short architecture string such as `x86-64` or `arm64`.",
    },
    SpecifierInfo {
        code: 'A',
        name: "OS image version",
        detail: "`IMAGE_VERSION=` from `/etc/os-release`.",
    },
    SpecifierInfo {
        code: 'b',
        name: "Boot ID",
        detail: "Boot ID of the running system.",
    },
    SpecifierInfo {
        code: 'B',
        name: "OS build ID",
        detail: "`BUILD_ID=` from `/etc/os-release`.",
    },
    SpecifierInfo {
        code: 'C',
        name: "Cache directory root",
        detail: "`/var/cache` or `$XDG_CACHE_HOME`.",
    },
    SpecifierInfo {
        code: 'd',
        name: "Credentials directory",
        detail: "Value of `$CREDENTIALS_DIRECTORY`.",
    },
    SpecifierInfo {
        code: 'D',
        name: "Shared data directory",
        detail: "`/usr/share/` or `$XDG_DATA_HOME`.",
    },
    SpecifierInfo {
        code: 'E',
        name: "Configuration directory root",
        detail: "`/etc/` or `$XDG_CONFIG_HOME`.",
    },
    SpecifierInfo {
        code: 'f',
        name: "Unescaped filename",
        detail: "Unescaped instance or prefix name with a leading `/`.",
    },
    SpecifierInfo {
        code: 'g',
        name: "User group",
        detail: "Group name of the service manager user.",
    },
    SpecifierInfo {
        code: 'G',
        name: "User GID",
        detail: "Numeric GID of the service manager user.",
    },
    SpecifierInfo {
        code: 'h',
        name: "User home directory",
        detail: "Home directory of the service manager user.",
    },
    SpecifierInfo {
        code: 'H',
        name: "Host name",
        detail: "Hostname of the running system.",
    },
    SpecifierInfo {
        code: 'i',
        name: "Instance name",
        detail: "Instance string between `@` and the unit suffix.",
    },
    SpecifierInfo {
        code: 'I',
        name: "Unescaped instance name",
        detail: "Same as `%i` with escaping undone.",
    },
    SpecifierInfo {
        code: 'j',
        name: "Final component of the prefix",
        detail: "Part after the last `-` in the unit prefix.",
    },
    SpecifierInfo {
        code: 'J',
        name: "Unescaped final prefix component",
        detail: "Same as `%j` with escaping undone.",
    },
    SpecifierInfo {
        code: 'l',
        name: "Short host name",
        detail: "Hostname truncated at the first dot.",
    },
    SpecifierInfo {
        code: 'L',
        name: "Log directory root",
        detail: "`/var/log` or `$XDG_STATE_HOME/log`.",
    },
    SpecifierInfo {
        code: 'm',
        name: "Machine ID",
        detail: "Machine ID of the running system.",
    },
    SpecifierInfo {
        code: 'M',
        name: "OS image identifier",
        detail: "`IMAGE_ID=` from `/etc/os-release`.",
    },
    SpecifierInfo {
        code: 'n',
        name: "Full unit name",
        detail: "Complete unit name including the suffix.",
    },
    SpecifierInfo {
        code: 'N',
        name: "Full unit name without suffix",
        detail: "Full unit name with the type suffix removed.",
    },
    SpecifierInfo {
        code: 'o',
        name: "OS ID",
        detail: "`ID=` from `/etc/os-release`.",
    },
    SpecifierInfo {
        code: 'p',
        name: "Prefix name",
        detail: "Part before the first `@` of the unit name.",
    },
    SpecifierInfo {
        code: 'P',
        name: "Unescaped prefix name",
        detail: "Same as `%p` with escaping undone.",
    },
    SpecifierInfo {
        code: 'q',
        name: "Pretty host name",
        detail: "`PRETTY_HOSTNAME=` from `/etc/machine-info`.",
    },
    SpecifierInfo {
        code: 's',
        name: "User shell",
        detail: "Shell of the service manager user.",
    },
    SpecifierInfo {
        code: 'S',
        name: "State directory root",
        detail: "`/var/lib` or `$XDG_STATE_HOME`.",
    },
    SpecifierInfo {
        code: 't',
        name: "Runtime directory root",
        detail: "`/run/` or `$XDG_RUNTIME_DIR`.",
    },
    SpecifierInfo {
        code: 'T',
        name: "Directory for temporary files",
        detail: "`/tmp` or `$TMPDIR`.",
    },
    SpecifierInfo {
        code: 'u',
        name: "User name",
        detail: "Name of the service manager user.",
    },
    SpecifierInfo {
        code: 'U',
        name: "User UID",
        detail: "Numeric UID of the service manager user.",
    },
    SpecifierInfo {
        code: 'v',
        name: "Kernel release",
        detail: "Identical to `uname -r`.",
    },
    SpecifierInfo {
        code: 'V',
        name: "Persistent temporary directory",
        detail: "`/var/tmp` or `$TMPDIR`.",
    },
    SpecifierInfo {
        code: 'w',
        name: "OS version ID",
        detail: "`VERSION_ID=` from `/etc/os-release`.",
    },
    SpecifierInfo {
        code: 'W',
        name: "OS variant ID",
        detail: "`VARIANT_ID=` from `/etc/os-release`.",
    },
    SpecifierInfo {
        code: 'y',
        name: "Path to the fragment",
        detail: "Path where the unit file is located.",
    },
    SpecifierInfo {
        code: 'Y',
        name: "Directory of the fragment",
        detail: "Directory part of `%y`.",
    },
    SpecifierInfo {
        code: '%',
        name: "Single percent sign",
        detail: "Literal `%`.",
    },
];

pub fn specifier_info(code: char) -> Option<&'static SpecifierInfo> {
    SPECIFIERS.iter().find(|spec| spec.code == code)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecifierToken {
    pub start: usize,
    pub end: usize,
    pub code: char,
    pub valid: bool,
}

/// Directives whose values legitimately contain literal percent signs (URL
/// percent escapes, calendar expressions, C-escaped data) and that are not
/// checked for `%` specifiers by validation or explained as specifiers on hover.
pub const SPECIFIER_LITERAL_DIRECTIVES: &[&str] =
    &["Documentation", "OnCalendar", "StandardInputData"];

/// Whether `%x` sequences in a directive's value are unit specifiers.
pub fn specifiers_expanded_in(directive: &str) -> bool {
    !SPECIFIER_LITERAL_DIRECTIVES.contains(&directive)
}

/// Finds `%x` specifiers in raw text. `%%` is a valid literal percent.
pub fn specifier_tokens(text: &str) -> Vec<SpecifierToken> {
    let mut out = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if ch != '%' {
            continue;
        }
        let Some(&(next_index, next)) = chars.peek() else {
            out.push(SpecifierToken {
                start: index,
                end: index + 1,
                code: '\0',
                valid: false,
            });
            break;
        };
        chars.next();
        let end = next_index + next.len_utf8();
        let valid = next == '%' || specifier_info(next).is_some();
        out.push(SpecifierToken {
            start: index,
            end,
            code: next,
            valid,
        });
    }
    out
}

pub fn specifier_markdown(spec: &SpecifierInfo) -> String {
    format!(
        "### `%{}` — {}\n\n{}\n\n[systemd.unit(5) — Specifiers]({}/systemd.unit.html#Specifiers)\n",
        spec.code, spec.name, spec.detail, DOCS_BASE
    )
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            current[j + 1] = (prev[j + 1] + 1).min(current[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut current);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directive_catalogue_contains_common_directives() {
        for name in [
            "Description",
            "ExecStart",
            "Environment",
            "PrivateTmp",
            "ListenStream",
            "OnCalendar",
            "WantedBy",
            "CPUQuota",
            "ConditionPathExists",
            "Address",
        ] {
            assert!(directive_known(name), "missing {name}");
        }
        assert!(directive_valid_in_section("ExecStart", "Service"));
        assert!(!directive_valid_in_section("ExecStart", "Unit"));
        assert!(directive_valid_in_section("Description", "Unit"));
    }

    #[test]
    fn suggestions_find_typos() {
        assert_eq!(similar_directive("ExecStrat"), Some("ExecStart"));
        assert_eq!(similar_section("Servce", "unit"), Some("Service"));
    }

    #[test]
    fn value_kinds_cover_common_directives() {
        assert_eq!(value_kind("Type"), ValueKind::Enum(TYPE_VALUES));
        assert_eq!(value_kind("PrivateTmp"), ValueKind::Boolean);
        assert_eq!(value_kind("TimeoutStartSec"), ValueKind::TimeSpan);
        assert_eq!(value_kind("MemoryMax"), ValueKind::ByteSize);
        assert_eq!(value_kind("WantedBy"), ValueKind::TargetList);
    }

    #[test]
    fn value_kinds_are_section_aware() {
        assert_eq!(
            value_kind_in_section("Type", "Service", "unit"),
            ValueKind::Enum(TYPE_VALUES)
        );
        assert_eq!(
            value_kind_in_section("Type", "Mount", "unit"),
            ValueKind::String
        );
        assert_eq!(
            value_kind_in_section("Type", "Match", "network"),
            ValueKind::String
        );
        assert_eq!(
            value_kind_in_section("Type", "Route", "network"),
            ValueKind::Enum(ROUTE_TYPE_VALUES)
        );
        assert_eq!(
            value_kind_in_section("Type", "WLAN", "netdev"),
            ValueKind::Enum(WLAN_TYPE_VALUES)
        );
        assert_eq!(
            value_kind_in_section("Broadcast", "Address", "network"),
            ValueKind::String
        );
        assert_eq!(
            value_kind_in_section("Broadcast", "Socket", "unit"),
            ValueKind::Boolean
        );
        assert_eq!(
            value_kind_in_section("IOReadBandwidthMax", "Service", "unit"),
            ValueKind::String
        );
        assert_eq!(
            value_kind_in_section("IOWriteBandwidthMax", "Service", "unit"),
            ValueKind::String
        );
        for (name, section, file_kind) in [
            ("ActivationPolicy", "Link", "network"),
            ("IPMasquerade", "Network", "network"),
            ("IPForward", "Network", "network"),
            ("UseDomains", "Network", "network"),
            ("RequiredForOnline", "Link", "network"),
            ("IgnoreCarrierLoss", "Network", "network"),
            ("WakeOnLan", "Link", "link"),
            ("WithoutRA", "DHCPv6", "network"),
            ("SendOption", "DHCPv4", "network"),
        ] {
            assert_ne!(
                value_kind_in_section(name, section, file_kind),
                ValueKind::Boolean,
                "{name} should not be a boolean"
            );
        }
    }

    #[test]
    fn repeatable_covers_credentials_and_network_lists() {
        for name in [
            "LoadCredential",
            "LoadCredentialEncrypted",
            "ImportCredential",
            "SetCredential",
            "SetCredentialEncrypted",
            "BindPaths",
            "ReadWritePaths",
            "Gateway",
            "AllowedIPs",
            "IOReadBandwidthMax",
            "IOWriteBandwidthMax",
        ] {
            assert!(directive_repeatable(name), "{name}");
        }
    }

    #[test]
    fn section_lookups_disambiguate_file_kind() {
        assert!(directive_valid_in_section_for_kind(
            "Description",
            "Link",
            "link"
        ));
        assert!(!directive_valid_in_section_for_kind(
            "Description",
            "Link",
            "network"
        ));
        assert!(directive_valid_in_section_for_kind(
            "ActivationPolicy",
            "Link",
            "network"
        ));
        assert!(!directive_valid_in_section_for_kind(
            "ActivationPolicy",
            "Link",
            "link"
        ));
        assert!(directive_valid_in_section_for_kind(
            "STP", "Bridge", "netdev"
        ));
        assert!(!directive_valid_in_section_for_kind(
            "STP", "Bridge", "network"
        ));
        assert!(directive_valid_in_section_for_kind(
            "FastLeave",
            "Bridge",
            "network"
        ));
        assert!(!directive_valid_in_section_for_kind(
            "FastLeave",
            "Bridge",
            "netdev"
        ));

        let unit_sections = directive_sections_for_kind("Description", "unit");
        assert!(unit_sections.contains(&"Unit"));
        assert!(!unit_sections.contains(&"Link"));

        let network_link: Vec<_> = directives_for_section_for_kind("Link", "network")
            .iter()
            .map(|d| d.name)
            .collect();
        assert!(network_link.contains(&"ActivationPolicy"));
        assert!(!network_link.contains(&"Description"));
        let link_link: Vec<_> = directives_for_section_for_kind("Link", "link")
            .iter()
            .map(|d| d.name)
            .collect();
        assert!(link_link.contains(&"Description"));
        assert!(!link_link.contains(&"ActivationPolicy"));

        assert_eq!(
            find_directive_for_kind("Type", Some("Match"), "network").map(|d| d.man),
            Some("systemd.network")
        );
        assert_eq!(
            find_directive_for_kind("Type", Some("Match"), "link").map(|d| d.man),
            Some("systemd.link")
        );
    }

    #[test]
    fn similar_section_ignores_huge_names() {
        let huge = "A".repeat(100_000);
        assert_eq!(similar_section(&huge, "unit"), None);
        assert_eq!(similar_section("", "unit"), None);
    }

    #[test]
    fn specifiers_parse_and_validate() {
        let tokens = specifier_tokens("%i %% %Q %");
        assert_eq!(tokens.len(), 4);
        assert!(tokens[0].valid && tokens[0].code == 'i');
        assert!(tokens[1].valid && tokens[1].code == '%');
        assert!(!tokens[2].valid && tokens[2].code == 'Q');
        assert!(!tokens[3].valid);
    }

    #[test]
    fn directive_markdown_links_the_man_page() {
        let directive = find_directive("ExecStart", Some("Service")).unwrap();
        let md = directive_markdown(directive, Some("Service"), value_kind("ExecStart"));
        assert!(md.contains("`ExecStart=`"));
        assert!(md.contains("systemd.service.html#ExecStart="));
    }
}
