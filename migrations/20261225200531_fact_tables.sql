CREATE TABLE IF NOT EXISTS FactUserQuestion (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    user_question TEXT,
    generated_on TIMESTAMP
);

CREATE TABLE IF NOT EXISTS FactAgentResponse (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    agent_response TEXT,
    generated_on TIMESTAMP,
    user_event_id UUID REFERENCES FactUserQuestion(id)
);
