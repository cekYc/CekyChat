use redb::{Database, ReadableTable, TableDefinition};
use std::path::Path;

// Table definitions
// PeerID -> Alias/Name
const CONTACTS: TableDefinition<&str, &str> = TableDefinition::new("contacts");
// (PeerID, Timestamp) -> JSON serialized message
const MESSAGES: TableDefinition<(&str, u64), &str> = TableDefinition::new("messages");

pub struct Db {
    db: Database,
}

impl Db {
    pub fn new<P: AsRef<Path>>(path: P) -> Result<Self, Box<dyn std::error::Error>> {
        let db = Database::create(path)?;
        
        // Ensure tables exist
        let write_txn = db.begin_write()?;
        {
            let _ = write_txn.open_table(CONTACTS)?;
            let _ = write_txn.open_table(MESSAGES)?;
        }
        write_txn.commit()?;
        
        Ok(Self { db })
    }

    pub fn save_contact(&self, peer_id: &str, alias: &str) -> Result<(), Box<dyn std::error::Error>> {
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(CONTACTS)?;
            table.insert(peer_id, alias)?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn get_contact(&self, peer_id: &str) -> Result<Option<String>, Box<dyn std::error::Error>> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(CONTACTS)?;
        if let Some(alias) = table.get(peer_id)? {
            Ok(Some(alias.value().to_string()))
        } else {
            Ok(None)
        }
    }

    pub fn get_all_contacts(&self) -> Result<Vec<(String, String)>, Box<dyn std::error::Error>> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(CONTACTS)?;
        let mut contacts = Vec::new();
        for result in table.iter()? {
            let (key, value) = result?;
            contacts.push((key.value().to_string(), value.value().to_string()));
        }
        Ok(contacts)
    }

    pub fn save_message(&self, peer_id: &str, timestamp: u64, message_json: &str) -> Result<(), Box<dyn std::error::Error>> {
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(MESSAGES)?;
            table.insert((peer_id, timestamp), message_json)?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn get_messages(&self, peer_id: &str) -> Result<Vec<(u64, String)>, Box<dyn std::error::Error>> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(MESSAGES)?;
        
        // Range over all messages for this peer_id
        let start = (peer_id, 0);
        let end = (peer_id, u64::MAX);
        let range = table.range(start..=end)?;
        
        let mut messages = Vec::new();
        for result in range {
            let (key, value) = result?;
            let (_, timestamp) = key.value();
            messages.push((timestamp, value.value().to_string()));
        }
        Ok(messages)
    }
}
