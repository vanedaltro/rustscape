//! Parquet and Arrow files.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use arrow_array::cast::AsArray;
use arrow_array::types::Float64Type;
use arrow_array::{ArrayRef, Float64Array, RecordBatch, StringArray};
use arrow_ipc::reader::{FileReader, read_footer_length};
use arrow_ipc::root_as_footer;
use arrow_ipc::writer::FileWriter;
use arrow_schema::{DataType, Field, Schema};
use parquet::arrow::ArrowWriter;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::file::properties::WriterProperties;
use parquet::schema::types::ColumnPath;
use rustscape_ir::Diagnostic;

use crate::export::{ExportUnits, Part, unwritten};
use crate::names::{error, unknown};
use crate::recorded::Results;

/// The key of the unit in the metadata of a field.
const UNIT: &str = "unit";
/// The key of the name of the model in the metadata of the table.
const MODEL: &str = "model";
/// Bytes that a Parquet writer may collect before it writes them.
const COLLECTED: usize = 64 << 20;

/// Values of a column that was read from a file.
#[derive(Debug, Clone, PartialEq)]
pub enum FrameValues {
    /// Numbers in the unit of the column.
    Numbers(Vec<f64>),
    /// Names, for example of modes.
    Text(Vec<String>),
}

/// A column that was read from a file.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameColumn {
    /// Full hierarchical name.
    pub name: String,
    /// The unit of the numbers, if the file names one.
    pub unit: Option<String>,
    /// The values.
    pub values: FrameValues,
}

/// A table that was read from a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// The name of the model, if the file has it.
    pub model: Option<String>,
    /// The columns in the order of the file. Files made by
    /// [`Results::write_parquet`] and [`Results::write_arrow`] begin with
    /// `time`.
    pub columns: Vec<FrameColumn>,
}

fn schema(results: &Results, units: ExportUnits) -> Schema {
    let field = |name: &str, kind: DataType, unit: Option<String>| {
        let metadata: HashMap<String, String> =
            unit.into_iter().map(|unit| (UNIT.to_owned(), unit)).collect();
        Field::new(name, kind, false).with_metadata(metadata)
    };
    let mut fields = vec![field("time", DataType::Float64, Some("s".to_owned()))];
    fields.extend(results.columns().iter().map(|column| match column.modes {
        Some(_) => field(&column.name, DataType::Utf8, None),
        None => field(&column.name, DataType::Float64, Some(units.of(column).to_string())),
    }));
    Schema::new(fields)
        .with_metadata(HashMap::from([(MODEL.to_owned(), results.model().to_owned())]))
}

impl Results {
    /// Writes a Parquet file.
    ///
    /// The table begins with the column `time`. Each column has the full name
    /// of its variable and its unit under the key `unit` of the field metadata;
    /// readers based on Arrow show it. The active mode of a chart is written as
    /// text and has no unit. The data are not compressed.
    ///
    /// # Errors
    ///
    /// Fails if writing fails or a variable is called `time`.
    pub fn write_parquet(
        &self,
        writer: impl Write + Send,
        units: ExportUnits,
    ) -> Result<(), Diagnostic> {
        self.check_titles()?;
        let schema = Arc::new(schema(self, units));
        // Computed numbers rarely repeat, names of modes always do.
        let mut properties = WriterProperties::builder().set_dictionary_enabled(false);
        for column in self.columns().iter().filter(|column| column.modes.is_some()) {
            let path = ColumnPath::from(column.name.clone());
            properties = properties.set_column_dictionary_enabled(path, true);
        }
        let failed = |problem| unwritten(&problem);
        let mut file = ArrowWriter::try_new(writer, Arc::clone(&schema), Some(properties.build()))
            .map_err(failed)?;
        for rows in self.parts() {
            file.write(&self.batch(&schema, rows, units)?).map_err(failed)?;
            if file.in_progress_size() > COLLECTED {
                file.flush().map_err(failed)?;
            }
        }
        file.close().map_err(failed)?;
        Ok(())
    }

    /// Writes an Arrow file, also known as Feather version 2. Names and units
    /// are stored as in [`Results::write_parquet`].
    ///
    /// # Errors
    ///
    /// Fails if writing fails or a variable is called `time`.
    pub fn write_arrow(&self, writer: impl Write, units: ExportUnits) -> Result<(), Diagnostic> {
        self.check_titles()?;
        let schema = Arc::new(schema(self, units));
        let failed = |problem| unwritten(&problem);
        let mut file = FileWriter::try_new_buffered(writer, &schema).map_err(failed)?;
        for rows in self.parts() {
            file.write(&self.batch(&schema, rows, units)?).map_err(failed)?;
        }
        file.finish().map_err(failed)
    }

    /// Some rows of the whole table.
    fn batch(
        &self,
        schema: &Arc<Schema>,
        rows: std::ops::Range<usize>,
        units: ExportUnits,
    ) -> Result<RecordBatch, Diagnostic> {
        let mut arrays: Vec<ArrayRef> =
            vec![Arc::new(Float64Array::from(self.read(0, rows.clone())?))];
        for column in 0..self.columns().len() {
            arrays.push(match self.part(column, rows.clone(), units)? {
                Part::Numbers(values) => Arc::new(Float64Array::from(values)),
                Part::Modes(names) => Arc::new(StringArray::from(names)),
            });
        }
        RecordBatch::try_new(Arc::clone(schema), arrays).map_err(|problem| unwritten(&problem))
    }
}

fn unreadable(problem: &dyn std::fmt::Display) -> Diagnostic {
    error(format!("the file cannot be read: {problem}"))
}

/// Reads a file. The libraries for the formats panic on some damaged files; that
/// becomes an error.
fn guarded(read: impl FnOnce() -> Result<Frame, Diagnostic>) -> Result<Frame, Diagnostic> {
    // Nothing that the closure used is seen again after a panic.
    catch_unwind(AssertUnwindSafe(read)).unwrap_or_else(|_| Err(unreadable(&"it is damaged")))
}

/// Checks that the blocks of an Arrow file lie within it, because the reader
/// reserves as much memory as the file claims to need.
fn check_blocks(reader: &mut (impl Read + Seek)) -> Result<(), Diagnostic> {
    let failed = |problem: std::io::Error| unreadable(&problem);
    let length = reader.seek(SeekFrom::End(0)).map_err(failed)?;
    let mut end = [0; 10];
    if length < end.len() as u64 {
        return Err(unreadable(&"it is too short"));
    }
    reader.seek(SeekFrom::End(-10)).map_err(failed)?;
    reader.read_exact(&mut end).map_err(failed)?;
    let size = read_footer_length(end).map_err(|problem| unreadable(&problem))?;
    let Some(start) = length.checked_sub(10 + size as u64) else {
        return Err(unreadable(&"it is incomplete"));
    };
    let mut footer = vec![0; size];
    reader.seek(SeekFrom::Start(start)).map_err(failed)?;
    reader.read_exact(&mut footer).map_err(failed)?;
    let footer = root_as_footer(&footer).map_err(|problem| unreadable(&problem))?;
    let blocks = [footer.dictionaries(), footer.recordBatches()];
    let inside = blocks.into_iter().flatten().flatten().all(|block| {
        let parts = [block.offset(), i64::from(block.metaDataLength()), block.bodyLength()];
        let end = parts.into_iter().try_fold(0_u64, |sum, part| {
            u64::try_from(part).ok().and_then(|part| sum.checked_add(part))
        });
        end.is_some_and(|end| end <= length)
    });
    if inside { Ok(()) } else { Err(unreadable(&"it is damaged")) }
}

impl Frame {
    /// Reads a Parquet file whose columns are numbers of type `double` or text.
    ///
    /// # Errors
    ///
    /// Fails if the file is damaged or has other columns or missing values.
    pub fn read_parquet(file: File) -> Result<Self, Diagnostic> {
        guarded(|| {
            let builder = ParquetRecordBatchReaderBuilder::try_new(file)
                .map_err(|problem| unreadable(&problem))?;
            let mut frame = Self::empty(builder.schema())?;
            for batch in builder.build().map_err(|problem| unreadable(&problem))? {
                frame.append(&batch.map_err(|problem| unreadable(&problem))?)?;
            }
            Ok(frame)
        })
    }

    /// Reads an Arrow file with the same kinds of columns as
    /// [`Frame::read_parquet`].
    ///
    /// # Errors
    ///
    /// Fails if the file is damaged or has other columns or missing values.
    pub fn read_arrow(reader: impl Read + Seek) -> Result<Self, Diagnostic> {
        guarded(|| {
            let mut reader = BufReader::new(reader);
            check_blocks(&mut reader)?;
            let reader =
                FileReader::try_new(reader, None).map_err(|problem| unreadable(&problem))?;
            let mut frame = Self::empty(&reader.schema())?;
            for batch in reader {
                frame.append(&batch.map_err(|problem| unreadable(&problem))?)?;
            }
            Ok(frame)
        })
    }

    /// The column with a name.
    ///
    /// # Errors
    ///
    /// Fails if there is no such column.
    pub fn column(&self, name: &str) -> Result<&FrameColumn, Diagnostic> {
        self.columns.iter().find(|column| column.name == name).ok_or_else(|| {
            unknown("there is no column", name, self.columns.iter().map(|c| c.name.as_str()))
        })
    }

    fn empty(schema: &Schema) -> Result<Self, Diagnostic> {
        let column = |field: &Arc<Field>| {
            let values = match field.data_type() {
                DataType::Float64 => FrameValues::Numbers(Vec::new()),
                DataType::Utf8 => FrameValues::Text(Vec::new()),
                other => {
                    let text = format!("column `{}` has the type {other}", field.name());
                    return Err(unreadable(&text));
                }
            };
            let unit = field.metadata().get(UNIT).cloned();
            Ok(FrameColumn { name: field.name().clone(), unit, values })
        };
        let columns = schema.fields().iter().map(column).collect::<Result<_, _>>()?;
        Ok(Self { model: schema.metadata().get(MODEL).cloned(), columns })
    }

    fn append(&mut self, batch: &RecordBatch) -> Result<(), Diagnostic> {
        for (column, array) in self.columns.iter_mut().zip(batch.columns()) {
            if array.null_count() > 0 {
                return Err(unreadable(&format!("column `{}` has missing values", column.name)));
            }
            match &mut column.values {
                FrameValues::Numbers(values) => {
                    if let Some(numbers) = array.as_primitive_opt::<Float64Type>() {
                        values.extend_from_slice(numbers.values());
                    }
                }
                FrameValues::Text(values) => {
                    if let Some(texts) = array.as_string_opt::<i32>() {
                        values.extend(texts.iter().flatten().map(str::to_owned));
                    }
                }
            }
        }
        Ok(())
    }
}
