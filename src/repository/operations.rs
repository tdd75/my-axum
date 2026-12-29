//! Common CRUD contracts. Each repository defines the columns, predicates and
//! assignments explicitly. A batch write always requires an ID selection.

macro_rules! changeset {
    ($name:ident { $($field:ident: $ty:ty),+ $(,)? }) => {
        #[derive(Default)]
        #[must_use]
        pub struct $name {
            $(pub $field: Option<$ty>,)+
        }

        impl $name {
            $(pub fn $field(mut self, value: $ty) -> Self {
                self.$field = Some(value);
                self
            })+

            pub fn is_empty(&self) -> bool {
                $(self.$field.is_none())&&+
            }
        }
    };
}

macro_rules! repository_crud {
    ($model:ident, $filter:ident, $changes:ident, $sort:ident.$direction:ident) => {
        impl $filter<'_> {
            fn ordered(&self) -> toasty::stmt::Query<toasty::stmt::List<$model>> {
                self.query().order_by($model::fields().$sort().$direction())
            }

            fn check_write_scope(&self) -> color_eyre::Result<()> {
                color_eyre::eyre::ensure!(self.ids.is_some(), "Batch writes require IDs");
                Ok(())
            }
        }

        pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<$model>> {
            Ok($model::filter($model::fields().id().eq(id))
                .first()
                .exec(&mut context.txn())
                .await?)
        }

        pub async fn find_one(context: &Context, filter: $filter<'_>) -> Result<Option<$model>> {
            if filter.matches_nothing() {
                return Ok(None);
            }
            Ok(filter.ordered().first().exec(&mut context.txn()).await?)
        }

        pub async fn find_many(context: &Context, filter: $filter<'_>) -> Result<Vec<$model>> {
            if filter.matches_nothing() {
                return Ok(Vec::new());
            }
            Ok(filter.ordered().exec(&mut context.txn()).await?)
        }

        pub async fn count(context: &Context, filter: $filter<'_>) -> Result<usize> {
            if filter.matches_nothing() {
                return Ok(0);
            }
            Ok(filter.query().count().exec(&mut context.txn()).await? as usize)
        }

        pub async fn update(context: &Context, id: Uuid, changes: $changes) -> Result<$model> {
            apply_changes(context, id, changes).await?;
            find_by_id(context, id)
                .await?
                .ok_or_else(|| color_eyre::eyre::eyre!(concat!(stringify!($model), " not found")))
        }

        pub async fn apply_changes(context: &Context, id: Uuid, changes: $changes) -> Result<()> {
            update_many(
                context,
                $filter {
                    ids: Some(&[id]),
                    ..Default::default()
                },
                changes,
            )
            .await
        }

        pub async fn update_many(
            context: &Context,
            filter: $filter<'_>,
            changes: $changes,
        ) -> Result<()> {
            filter.check_write_scope()?;
            if filter.matches_nothing() {
                return Ok(());
            }
            write_changes(context, filter, changes).await
        }

        pub async fn delete(context: &Context, row: $model) -> Result<()> {
            row.delete().exec(&mut context.txn()).await?;
            Ok(())
        }

        pub async fn delete_by_id(context: &Context, id: Uuid) -> Result<()> {
            delete_many(
                context,
                $filter {
                    ids: Some(&[id]),
                    ..Default::default()
                },
            )
            .await
        }

        pub async fn delete_many(context: &Context, filter: $filter<'_>) -> Result<()> {
            filter.check_write_scope()?;
            if filter.matches_nothing() {
                return Ok(());
            }
            filter.query().delete().exec(&mut context.txn()).await?;
            Ok(())
        }
    };
}

macro_rules! paged_search {
    ($model:ident, $filter:ident, $params:ident) => {
        #[derive(Default)]
        pub struct $params<'a> {
            pub filter: $filter<'a>,
            pub page: Option<u64>,
            pub page_size: Option<u64>,
        }

        pub async fn search(
            context: &Context,
            params: &$params<'_>,
        ) -> Result<(Vec<$model>, usize)> {
            let total = count(context, params.filter).await?;
            if total == 0 {
                return Ok((Vec::new(), 0));
            }
            let mut query = params.filter.ordered();
            if let Some(size) = params.page_size {
                let offset = $crate::core::db::pagination::calculate_offset(params.page, size);
                query = query.limit(size as usize).offset(offset as usize);
            }
            Ok((query.exec(&mut context.txn()).await?, total))
        }
    };
}
