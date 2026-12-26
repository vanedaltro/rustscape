//! Projects: model files that belong together.

use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use rustscape::multibody::Import;
use rustscape::session::{Project, dialect};

use crate::foreign::{Give, In, Made, Text, Texts, Use};
use crate::list::{rustscape_names, texts};
use crate::message::{Messages, rustscape_messages};
use crate::model::{Built, rustscape_model};
use crate::object::Opaque;
use crate::status::{call, rustscape_status};

/// Files, directories and texts with models.
pub struct rustscape_project {
    _private: [u8; 0],
}

/// A project that several threads can use. Nothing calls the program while it
/// is locked, so waiting is safe.
#[derive(Debug, Default)]
pub struct Shared(RwLock<Project>);

impl Shared {
    pub fn read(&self) -> RwLockReadGuard<'_, Project> {
        self.0.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn write(&self) -> RwLockWriteGuard<'_, Project> {
        self.0.write().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Opaque for rustscape_project {
    type Value = Shared;
    const NAME: &'static str = "project";
}

/// Makes a project with only the built-in library.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_new(project: Made<rustscape_project>) -> rustscape_status {
    call(|| {
        project.clear("project")?;
        project.put(Shared::default());
        Ok(())
    })
}

/// Makes a project with a model file or a directory.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_open(
    path: Text,
    project: Made<rustscape_project>,
) -> rustscape_status {
    call(|| {
        project.clear("project")?;
        project.put(Shared(RwLock::new(Project::open(path.get("path")?)?)));
        Ok(())
    })
}

/// Makes a project with one text, as if it stood in a file with this path below
/// the root, such as `pumps/gear.scape`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_from_text(
    path: Text,
    text: Text,
    project: Made<rustscape_project>,
) -> rustscape_status {
    call(|| {
        project.clear("project")?;
        let own = Project::from_text(path.get("path")?, text.get("text")?);
        project.put(Shared(RwLock::new(own)));
        Ok(())
    })
}

/// Adds a model file or a directory. A file that ends in `.osdi` holds compiled
/// compact models. It is native code, which can do anything from now on: name
/// only a file that you trust.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_add_path(
    project: Use<rustscape_project>,
    path: Text,
) -> rustscape_status {
    call(|| project.get()?.write().add_path(path.get("path")?))
}

/// Adds a file or directory with definitions that the models use.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_add_library(
    project: Use<rustscape_project>,
    path: Text,
) -> rustscape_status {
    call(|| project.get()?.write().add_library(path.get("path")?))
}

/// Adds a file in Verilog-A, which ends in `.va`, whose modules the components
/// use. To a project in digital Verilog, it adds another file of this language,
/// which ends in `.v`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_add_verilog(
    project: Use<rustscape_project>,
    path: Text,
) -> rustscape_status {
    call(|| project.get()?.write().add_verilog(path.get("path")?))
}

/// Says which domain nets of a discipline have in files in Verilog-A, such as
/// `foundation.electrical.electrical`. The usual disciplines have one.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_add_discipline(
    project: Use<rustscape_project>,
    name: Text,
    domain: Text,
) -> rustscape_status {
    call(|| {
        project.get()?.write().add_discipline(name.get("name")?, domain.get("domain")?);
        Ok(())
    })
}

/// Adds a robot from a file in URDF as a component with the name of the robot.
/// Its first link is fixed to the ground, and each driven joint has a port with
/// its name.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_add_robot(
    project: Use<rustscape_project>,
    path: Text,
) -> rustscape_status {
    call(|| project.get()?.write().add_robot(path.get("path")?))
}

/// Adds a robot like `rustscape_project_add_robot`, with its meshes. `meshes` is
/// the folder with their files, where paths with `package://` begin; no file
/// outside it is read.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_add_robot_with_meshes(
    project: Use<rustscape_project>,
    path: Text,
    meshes: Text,
) -> rustscape_status {
    call(|| {
        let meshes = Some(meshes.get("meshes")?.into());
        let import = Import { meshes, ..Import::default() };
        project.get()?.write().add_robot_with(path.get("path")?, &import)
    })
}

/// Answers models in Verilog-A and compiled ones that ask the simulator for a
/// value with `$simparam`, such as `gmin`. Without an answer, they use the default
/// that they name themselves, or fail if there is none.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_set_simulator_value(
    project: Use<rustscape_project>,
    name: Text,
    value: f64,
) -> rustscape_status {
    call(|| {
        project.get()?.write().set_simulator_value(name.get("name")?, value);
        Ok(())
    })
}

/// Says for which program the netlists among the files were written: `ngspice`,
/// the default, `ltspice` or `pspice`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_set_dialect(
    project: Use<rustscape_project>,
    name: Text,
) -> rustscape_status {
    call(|| {
        let dialect = dialect(name.get("name")?)?;
        project.get()?.write().set_dialect(dialect);
        Ok(())
    })
}

/// Declares a function that equations of components in Scape call by its name,
/// and that `rustscape_simulation_set_function` supplies to each simulation.
///
/// `arguments` has the unit of each argument and `result` that of the result,
/// such as `m/s`, or `1` for a number. The function gets and returns numbers in
/// SI units. A model needs only the functions that it calls.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_add_function(
    project: Use<rustscape_project>,
    name: Text,
    arguments: Texts,
    count: usize,
    result: Text,
) -> rustscape_status {
    call(|| {
        let units = arguments.get(count, "arguments")?;
        let (name, result) = (name.get("name")?, result.get("result")?);
        project.get()?.write().add_function(name, &units, result)
    })
}

/// Adds a text as if it stood in a file with this path below the root.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_add_text(
    project: Use<rustscape_project>,
    path: Text,
    text: Text,
) -> rustscape_status {
    call(|| {
        project.get()?.write().add_text(path.get("path")?, text.get("text")?);
        Ok(())
    })
}

/// Gives the names of all components that can be built, without those of
/// libraries.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_components(
    project: In<rustscape_project>,
    names: Made<rustscape_names>,
) -> rustscape_status {
    call(|| {
        names.clear("names")?;
        names.put(texts(&project.get()?.read().components()));
        Ok(())
    })
}

/// Looks for mistakes in all files without building a complete model. Finding
/// some is a success of this function.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_check(
    project: In<rustscape_project>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&project.get()?.read().check()));
        Ok(())
    })
}

/// Builds a component with everything it contains.
///
/// `component` can be null if there is only one. The parameters and start values
/// called `names` get the `values`, such as `4.7 kOhm`; both lists have `count`
/// entries.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_model(
    project: In<rustscape_project>,
    component: Text,
    names: Texts,
    values: Texts,
    count: usize,
    model: Made<rustscape_model>,
) -> rustscape_status {
    call(|| {
        model.clear("model")?;
        let names = names.get(count, "names")?;
        let overrides: Vec<_> = names.into_iter().zip(values.get(count, "values")?).collect();
        let own = project.get()?;
        model.put(Built::new(own.read().model(component.optional("component")?, &overrides)?));
        Ok(())
    })
}

/// Releases a project. Models made from it stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_release(project: Give<rustscape_project>) -> rustscape_status {
    call(|| project.release())
}
