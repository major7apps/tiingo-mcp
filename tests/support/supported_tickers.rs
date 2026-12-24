use std::io::Write;

pub const CSV: &str = "\
ticker,exchange,assetType,priceCurrency,startDate,endDate
000001,SHE,Stock,CNY,2007-01-04,2026-12-23
AAPL,NASDAQ,Stock,USD,1980-12-12,2026-12-23
AAPLX,NMFQS,Mutual Fund,USD,,
AAPU,NASDAQ,ETF,USD,2022-08-09,2026-12-23
MSFT,NASDAQ,Stock,USD,1986-03-13,2026-12-23
";

/// Build the single-entry deflated archive that Tiingo publishes.
pub fn archive(name: &str, csv: &[u8]) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    archive.start_file(name, options).unwrap();
    archive.write_all(csv).unwrap();
    archive.finish().unwrap().into_inner()
}
