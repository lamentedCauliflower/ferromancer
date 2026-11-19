-- A Claim is Ferromancer's exclusive mark that a Run is handling an item. The key makes a second one impossible,
-- so taking one is a plain insert. Pull requests (tickets 15, 17) use the same table: `issue` is the item's number.
create table claims (
    repo text not null,
    issue bigint not null,
    primary key (repo, issue)
);
-- What a Task Run was started for; null for Runs started by hand.
alter table runs add column repo text, add column issue bigint;
