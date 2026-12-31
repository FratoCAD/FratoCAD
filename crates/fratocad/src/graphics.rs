//! Which graphics interface draws the window: the setting `graphics`, the option `--graphics` for a
//! window that cannot be read, and what is said about the graphics card. Spec: `docs/specs/settings.md`.

use std::sync::Arc;

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu::{AdapterInfo, Backend, Backends, Instance, MemoryHints};
use frato_command::{
    Choice, CommandGroup, CommandSpec, Fallback, Message, ParamKind, ParamSpec, Text,
};
use frato_viewport::gpu::with_windows_compiler;
use serde_json::Value;

pub const INTERFACE: &str = "interface";

/// Who talks to the graphics card.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Interface {
    /// Whichever has the best card behind it.
    #[default]
    Automatic,
    Direct3D,
    Vulkan,
}

const fn choice(key: &'static str, label: Text) -> Choice {
    Choice {
        key,
        label,
        also: &[],
    }
}

const CHOICES: [Choice; 3] = [
    choice("automatic", Text::new("automatic", "automatisch")),
    choice("dx12", Text::new("Direct3D 12", "Direct3D 12")),
    choice("vulkan", Text::new("Vulkan", "Vulkan")),
];

pub const COMMAND: CommandSpec = CommandSpec {
    id: "settings.graphics",
    word: Text::new("graphics", "grafik"),
    label: Text::new("Graphics interface", "Grafikschnittstelle"),
    help: Text::new(
        "If the model is black, flickers or is missing, the other interface may help. Counts from the next start.",
        "Ist das Modell schwarz, flackert es oder fehlt es, hilft oft die andere Schnittstelle. Gilt ab dem \
         nächsten Start.",
    ),
    group: CommandGroup::File,
    shortcut: None,
    params: &[ParamSpec {
        name: INTERFACE,
        label: Text::new("Interface", "Schnittstelle"),
        kind: ParamKind::Choice(&CHOICES),
        fallback: Fallback::Required,
    }],
};

impl Interface {
    pub const ALL: [Self; 3] = [Self::Automatic, Self::Direct3D, Self::Vulkan];

    fn choice(self) -> &'static Choice {
        let [automatic, direct3d, vulkan] = const { &CHOICES };
        match self {
            Self::Automatic => automatic,
            Self::Direct3D => direct3d,
            Self::Vulkan => vulkan,
        }
    }

    /// Its name in the settings, in the command and on the command line.
    pub fn key(self) -> &'static str {
        self.choice().key
    }

    pub fn label(self) -> Text {
        self.choice().label
    }

    pub fn named(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|own| own.key() == key)
    }

    pub fn of(params: &Value) -> Option<Self> {
        Self::named(params.get(INTERFACE)?.as_str()?)
    }

    fn backends(self) -> Backends {
        match self {
            Self::Automatic => Backends::DX12 | Backends::VULKAN,
            Self::Direct3D => Backends::DX12,
            Self::Vulkan => Backends::VULKAN,
        }
    }
}

/// What the window is opened with, and what has to be said about it.
#[derive(Debug, Default, PartialEq)]
pub struct Decision {
    pub interface: Interface,
    pub remark: Option<Message>,
}

/// The option of the command line goes before the variable `WGPU_BACKEND`, and that before the setting.
/// `is_there` says whether a card answers to an interface.
pub fn decide(
    option: Option<Interface>,
    variable: Option<&str>,
    setting: Interface,
    is_there: impl Fn(Interface) -> bool,
) -> Decision {
    let named = variable.filter(|_| option.is_none());
    let from_variable = named.map(|names| {
        // The same names as the library takes: several with commas between them.
        let both = Backends::from_comma_list(names) & Interface::Automatic.backends();
        Interface::ALL
            .into_iter()
            .find(|own| own.backends() == both)
    });
    if from_variable == Some(None) {
        let names = named.unwrap_or_default();
        return Decision {
            interface: Interface::Automatic,
            remark: Some(Message::new(
                format!(
                    "WGPU_BACKEND asks for {names}. FratoCAD draws with dx12 or vulkan only and has chosen itself."
                ),
                format!(
                    "In WGPU_BACKEND steht {names}. FratoCAD zeichnet nur mit dx12 oder vulkan und hat \
                     selbst gewählt."
                ),
            )),
        };
    }
    let interface = option.or(from_variable.flatten()).unwrap_or(setting);
    if interface == Interface::Automatic || is_there(interface) {
        return Decision {
            interface,
            remark: None,
        };
    }
    let label = interface.label();
    Decision {
        interface: Interface::Automatic,
        remark: Some(Message::new(
            format!(
                "No graphics card here answers to {}. FratoCAD has taken the other interface.",
                label.en
            ),
            format!(
                "Über {} meldet sich hier keine Grafikkarte. FratoCAD hat die andere Schnittstelle genommen.",
                label.de
            ),
        )),
    }
}

fn setup(interface: Interface) -> WgpuSetupCreateNew {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor = with_windows_compiler(setup.instance_descriptor);
    setup.instance_descriptor.backends = interface.backends();
    let usual = Arc::clone(&setup.device_descriptor);
    setup.device_descriptor = Arc::new(move |adapter| {
        let mut device = usual(adapter);
        // Else 192 MB are taken in two blocks at once, of which an empty window fills 53.
        device.memory_hints = MemoryHints::MemoryUsage;
        device
    });
    setup
}

/// Whether a graphics card, or a program that stands in for one, answers to it.
pub fn is_there(interface: Interface) -> bool {
    let instance = Instance::new(setup(interface).instance_descriptor);
    !pollster::block_on(instance.enumerate_adapters(interface.backends())).is_empty()
}

pub fn configuration(interface: Interface) -> WgpuConfiguration {
    WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup(interface)),
        ..WgpuConfiguration::default()
    }
}

/// Card, driver and interface in one line.
pub fn describe(info: &AdapterInfo) -> String {
    let interface = match info.backend {
        Backend::Dx12 => "Direct3D 12",
        Backend::Vulkan => "Vulkan",
        other => other.to_str(),
    };
    let driver = format!("{} {}", info.driver, info.driver_info);
    let parts = [info.name.trim(), driver.trim(), interface];
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join(", ")
}

/// Said in a window of Windows, because the own one cannot be drawn.
pub fn no_window(error: &eframe::Error) -> Message {
    if !matches!(error, eframe::Error::Wgpu(_)) {
        return Message::new(
            format!("FratoCAD cannot open its window: {error}"),
            format!("FratoCAD kann sein Fenster nicht öffnen: {error}"),
        );
    }
    Message::new(
        "FratoCAD cannot open its window: neither Direct3D 12 nor Vulkan works on this computer. \
         A newer driver for the graphics card usually helps. You can also start the program with \
         --graphics dx12 or --graphics vulkan.",
        "FratoCAD kann sein Fenster nicht öffnen: Auf diesem Rechner geht weder Direct3D 12 noch Vulkan. \
         Meist hilft ein neuer Treiber für die Grafikkarte. Du kannst das Programm auch mit \
         --graphics dx12 oder --graphics vulkan starten.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::wgpu::Dx12Compiler;

    #[test]
    fn every_interface_takes_the_shader_compiler_of_windows() {
        for interface in Interface::ALL {
            let instance = setup(interface).instance_descriptor;
            let compiler = instance.backend_options.dx12.shader_compiler;
            assert!(matches!(compiler, Dx12Compiler::Fxc), "{interface:?}");
        }
    }

    #[test]
    fn the_command_line_goes_first_and_what_is_not_there_is_replaced_and_said() {
        use Interface::{Automatic, Direct3D, Vulkan};
        let only_dx12 = |interface| interface == Direct3D;
        for (option, variable, setting, expected, is_said) in [
            (None, None, Automatic, Automatic, false),
            (None, None, Direct3D, Direct3D, false),
            (None, Some("dx12"), Vulkan, Direct3D, false),
            (None, Some("VULKAN,dx12"), Direct3D, Automatic, false),
            (Some(Direct3D), Some("vulkan"), Vulkan, Direct3D, false),
            // An interface that no card answers to.
            (None, None, Vulkan, Automatic, true),
            (Some(Vulkan), None, Direct3D, Automatic, true),
            // One that this program does not draw with; the library would panic.
            (None, Some("gl"), Direct3D, Automatic, true),
            (None, Some("nonsense"), Direct3D, Automatic, true),
            (Some(Direct3D), Some("gl"), Automatic, Direct3D, false),
        ] {
            let found = decide(option, variable, setting, only_dx12);
            let given = format!("{option:?} {variable:?} {setting:?}");
            assert_eq!(found.interface, expected, "{given}");
            assert_eq!(found.remark.is_some(), is_said, "{given}");
        }
    }
}
